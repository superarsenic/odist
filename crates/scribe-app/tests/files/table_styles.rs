use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{KeyUpEvent, Keystroke, TestAppContext, px, size};
use scribe_core::style::BorderLine;
use scribe_core::{CellPlace, CellSide, ShownParts};

impl Shelf {
    pub fn press_and_release_enter(&mut self) {
        self.strike("enter");
        self.release("enter");
    }

    pub fn release(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.cx.simulate_event(KeyUpEvent { keystroke });
        self.cx.run_until_parked();
    }

    fn style_of_table(&mut self) -> (String, ShownParts, usize) {
        self.on_page(|page| {
            let table = page.document().table_around(page.selection()).unwrap();
            let node = page.document().node(table.id()).unwrap();
            let key = node.table_style_key().to_owned();
            (key, node.shown_parts(), table.header_row_count())
        })
    }

    fn line_below_first_cell(&mut self) -> BorderLine {
        self.on_page(|page| {
            let table = page.document().table_around(page.selection()).unwrap();
            let look = page.document().table_look(&table, page.styles().tables());
            look.border_at(CellPlace { row: 0, column: 0 }, CellSide::Bottom)
        })
    }

    fn own_table_styles(&mut self) -> Vec<(String, String)> {
        self.cx.read(|cx| {
            let styles = &self.project.read(cx).styles().tables;
            let own = styles.own();
            own.map(|id| (id.to_string(), styles.name(id).unwrap().to_owned()))
                .collect()
        })
    }
}

fn open(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "text");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(2200.0)));
    shelf.command("editor.table.insert");
    shelf.command("editor.table.styles");
    shelf
}

#[gpui::test]
fn all_ready_made_styles_fit_into_the_narrowest_panel(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    for _ in 0..2 {
        shelf.command("view.pageSetup.narrower");
    }
    let form = shelf.area("settings-form").unwrap();
    for name in [
        "table-style-Purple header",
        "table-style-Purple stripes",
        "table-style-Purple lines",
        "table-style-Purple grid",
    ] {
        let preview = shelf.area(name).unwrap();
        assert!(preview.right() <= form.right() - px(14.0), "{name}");
        assert!(preview.size.width > px(40.0));
    }
    finish(&mut shelf);
}

#[gpui::test]
fn a_ready_made_style_is_chosen_with_the_arrows(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.strike("down right down");
    shelf.press_and_release_enter();
    let (key, parts, headers) = shelf.style_of_table();
    assert_eq!((key.as_str(), headers), ("blue-stripes", 1));
    assert!(parts.striped_rows);
    shelf.strike("right");
    shelf.press_and_release_enter();
    assert_eq!(shelf.style_of_table().0, "green-stripes");
    shelf.strike("escape ctrl-z");
    assert_eq!(shelf.style_of_table().0, "blue-stripes");
    finish(&mut shelf);
}

#[gpui::test]
fn the_parts_of_a_style_are_switched_on_and_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.point_and_click("table-style-Blue stripes");
    shelf.point_and_click("switch-Total row");
    shelf.point_and_click("switch-First column");
    shelf.point_and_click("switch-Header row");
    let (_, parts, headers) = shelf.style_of_table();
    assert!(parts.total_row && parts.first_column && !parts.last_column);
    assert_eq!(headers, 0);
    shelf.point_and_click("switch-Header row");
    shelf.point_and_click("switch-Striped rows");
    let (_, parts, headers) = shelf.style_of_table();
    assert_eq!((parts.striped_rows, headers), (false, 1));
    finish(&mut shelf);
}

#[gpui::test]
fn an_own_style_is_saved_named_changed_and_deleted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.point_and_click("table-style-Blue stripes");
    shelf.point_and_click("Save this look as a style");
    let (key, name) = shelf.own_table_styles().remove(0);
    assert_eq!(name, "My table style");
    assert_eq!(shelf.style_of_table().0, key);
    shelf.cx.simulate_input("Prices");
    shelf.strike("enter");
    assert_eq!(
        shelf.own_table_styles(),
        [(key.clone(), "Prices".to_owned())]
    );
    assert!(shelf.has("table-style-Prices"));

    shelf.point_and_click("table-style-Red lines");
    let red = shelf.line_below_first_cell();
    assert_eq!(red.color.unwrap().text(), "#c00000");
    shelf.point_and_click("Update to match this table: Prices");
    assert_eq!(shelf.style_of_table().0, key);
    assert_eq!(shelf.line_below_first_cell(), red);

    shelf.point_and_click("Delete this style: Prices");
    assert!(shelf.own_table_styles().is_empty());
    assert!(!shelf.has("table-style-Prices"));
    assert_eq!(shelf.line_below_first_cell(), BorderLine::HAIRLINE);
    finish(&mut shelf);
}

#[gpui::test]
fn an_empty_name_is_refused_and_a_taken_one_numbered(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = open(&folder, cx);
    shelf.point_and_click("Save this look as a style");
    shelf.strike("backspace enter");
    assert_eq!(shelf.own_table_styles()[0].1, "My table style");
    shelf.point_and_click("Save this look as a style");
    shelf.cx.simulate_input("My table style");
    shelf.strike("enter");
    let names: Vec<_> = shelf
        .own_table_styles()
        .into_iter()
        .map(|own| own.1)
        .collect();
    assert_eq!(names, ["My table style", "My table style 2"]);
    assert!(shelf.has("table-style-name-My table style 2"));
    finish(&mut shelf);
}
