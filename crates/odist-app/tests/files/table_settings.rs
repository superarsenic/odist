use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, TestAppContext, px, size};
use odist_app::editor::{Page, TableValues};
use odist_commands::Command;
use odist_core::style::{BorderLine, LineStyle};
use odist_core::{
    CellSide, ColorChoice, NamedColor, Position, Selection, TableAlignment, TableCell,
    TextDirection,
};
use odist_workspace::Switch;

const PANEL: &str = "ctrl-alt-shift-l";

impl Shelf {
    pub fn command(&mut self, id: &str) {
        let title = Command::find(id).unwrap().title;
        self.strike("ctrl-shift-p");
        self.cx.simulate_input(title);
        self.strike("enter");
    }

    fn table(&mut self) -> TableValues {
        self.on_page(|page| page.table_values().unwrap())
    }

    fn border(&mut self, side: CellSide) -> BorderLine {
        self.on_page(|page| {
            let caret = page.selection().caret.node;
            let table = page.document().table_at(caret).unwrap();
            let cell = *page.document().cell_holding(&table, caret).unwrap();
            let look = page.document().table_look(&table, page.styles().tables());
            look.border_at(cell.place, side)
        })
    }

    pub fn select_blocks(&mut self, anchor: usize, caret: usize) {
        let place =
            |page: &Page, index| Position::new(page.document().block_at(index).unwrap().id, 0);
        self.view(|view, window, cx| {
            view.with_page(window, cx, |page| {
                let (anchor, caret) = (place(page, anchor), place(page, caret));
                page.select(Selection { anchor, caret });
            });
        });
        self.cx.run_until_parked();
    }

    fn put_caret_in(&mut self, block: usize) {
        self.select_blocks(block, block);
    }

    pub fn block_with_caret(&mut self) -> usize {
        self.on_page(|page| {
            let caret = page.selection().caret.node;
            let mut blocks = page.document().blocks();
            blocks.position(|block| block.id == caret).unwrap()
        })
    }

    pub fn tab(&mut self) -> &'static str {
        let headings = [
            ("settings-heading-Page", "Page"),
            ("settings-heading-Text", "Text"),
            ("settings-heading-Table", "Table"),
            ("settings-heading-Image", "Image"),
            ("settings-heading-Box", "Box"),
            ("settings-heading-Comments", "Comments"),
            ("settings-heading-Revisions", "Revisions"),
        ];
        let shown = headings.into_iter().find(|(name, _)| self.has(name));
        shown.map_or("", |(_, tab)| tab)
    }

    pub fn is_text_focused(&mut self) -> bool {
        let before = self.written();
        self.strike("q");
        let is_written = self.written() != before;
        if is_written {
            self.strike("ctrl-z");
        }
        is_written
    }
}

fn open(folder: &TestFolder, cx: &mut TestAppContext) -> (Shelf, usize) {
    folder.write("One", "text");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(2200.0)));
    shelf.command("editor.table.insert");
    let first = shelf.block_with_caret();
    (shelf, first)
}

fn cells(page: &Page) -> Vec<TableCell> {
    let table = page.document().table_around(page.selection()).unwrap();
    table.cells().to_vec()
}

#[gpui::test]
fn the_table_tab_changes_the_size_of_the_table(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, _) = open(&folder, cx);
    shelf.command("editor.table.properties");
    assert_eq!(shelf.tab(), "Table");
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("80");
    shelf.strike("enter");
    let width = shelf.table().width;
    assert!((width - 80.0).abs() < 0.1, "{width}");
    shelf.enter_number("table-field-Indent from left", "10");
    assert!((shelf.table().indent - 10.0).abs() < 0.1);
    shelf.enter_number("table-field-Column width", "40");
    assert!((shelf.table().column_width - 40.0).abs() < 0.1);
    shelf.enter_number("table-field-Least row height", "20");
    assert!((shelf.table().row_height - 20.0).abs() < 0.1);
    shelf.point_and_click("switch-Rows may break across pages");
    assert!(shelf.table().breaks_across_pages);
    shelf.point_and_click("table-field-Position");
    shelf.strike("down enter");
    assert_eq!(shelf.table().alignment, TableAlignment::Center);
    shelf.point_and_click("action-editor.table.fitPage");
    let whole = shelf.table();
    assert!((whole.width - whole.available).abs() < 0.1);
    finish(&mut shelf);
}

#[gpui::test]
fn the_table_tab_changes_borders_shading_and_padding(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, _) = open(&folder, cx);
    shelf.command("editor.table.look");
    shelf.point_and_click("editor.table.borders.color.red");
    let red = shelf.border(CellSide::Top);
    assert_eq!(red.text(), "solid 0.00 #c00000");
    assert_eq!(shelf.border(CellSide::Bottom), red);
    shelf.point_and_click("editor.table.borders.edges.top");
    shelf.point_and_click("editor.table.borders.color.blue");
    assert_eq!(shelf.border(CellSide::Top).text(), "solid 0.00 #1f5fbf");
    assert_eq!(shelf.border(CellSide::Bottom), red);
    let bottom = shelf.area("editor.table.borders.edges.bottom").unwrap();
    shelf.cx.simulate_click(bottom.center(), Modifiers::shift());
    shelf.point_and_click("Thicker");
    assert_eq!(shelf.border(CellSide::Top).width, 1.0);
    assert_eq!(shelf.border(CellSide::Bottom).text(), "solid 1.00 #c00000");
    assert_eq!(shelf.border(CellSide::Left).width, 0.0);
    shelf.point_and_click("editor.table.borders.edges.none");
    assert_eq!(shelf.border(CellSide::Top).style, LineStyle::None);

    shelf.point_and_click("field-Shading");
    shelf.point_and_click("swatch-Light green");
    let green = ColorChoice::Named(NamedColor::Green);
    assert_eq!(shelf.table().shading, Some(green));
    shelf.enter_number("table-field-Left", "20");
    let padding = shelf.table().padding;
    assert_eq!((padding.left, padding.right), (20.0, 6.0));
    finish(&mut shelf);
}

#[gpui::test]
fn the_values_are_those_of_the_cell_with_the_caret(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, first) = open(&folder, cx);
    shelf.strike(PANEL);
    shelf.enter_number("table-field-Left", "40");
    shelf.put_caret_in(first + 1);
    shelf.point_and_click("table-Increase: Left");
    assert_eq!(shelf.table().padding.left, 6.25);
    shelf.point_and_click("section-ROWS AND COLUMNS");
    assert!(!shelf.has("action-editor.table.rowBelow"));
    shelf.point_and_click("section-ROWS AND COLUMNS");
    assert!(shelf.has("action-editor.table.rowBelow"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_buttons_of_the_tab_leave_the_keyboard_in_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, first) = open(&folder, cx);
    shelf.command("editor.table.properties");
    shelf.strike("escape");
    assert!(shelf.has("settings"));
    assert!(shelf.is_text_focused());
    for button in [
        "action-editor.table.rowBelow",
        "editor.table.borders.edges.top",
        "editor.table.borders.color.red",
        "Thicker",
        "section-SHADING",
    ] {
        shelf.point_and_click(button);
        assert!(shelf.is_text_focused(), "{button}");
    }
    assert_eq!(shelf.on_page(|page| cells(page).len()), 12);
    shelf.point_and_click("action-editor.table.merge");
    assert_eq!(shelf.on_page(|page| cells(page).len()), 12);
    shelf.select_blocks(first, first + 1);
    shelf.point_and_click("action-editor.table.merge");
    assert_eq!(shelf.on_page(|page| cells(page).len()), 11);
    shelf.command("editor.table.properties");
    assert!(!shelf.has("settings"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_panel_follows_the_caret_into_and_out_of_tables(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, first) = open(&folder, cx);
    shelf.put_caret_in(0);
    shelf.strike(PANEL);
    assert_eq!(shelf.tab(), "Page");
    shelf.point_and_click("tool-settingsText");
    shelf.put_caret_in(first);
    assert_eq!(shelf.tab(), "Table");
    shelf.select_blocks(first, first + 1);
    assert_eq!(shelf.tab(), "Table");
    shelf.put_caret_in(0);
    assert_eq!(shelf.tab(), "Text");
    shelf.point_and_click("tool-settingsTable");
    assert!(shelf.has("action-editor.table.insertSized"));
    assert!(!shelf.has("table-field-Width"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_panel_opens_itself_in_tables_only_when_asked_to(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, first) = open(&folder, cx);
    shelf.put_caret_in(0);
    shelf.put_caret_in(first);
    assert!(!shelf.has("settings"));
    shelf.command("view.tableSettings.automatic");
    let is_on = shelf.cx.read(|cx| {
        let settings = shelf.project.read(cx).settings();
        settings.unwrap().is_on(Switch::TableSettingsInTables)
    });
    assert!(is_on);
    assert_eq!(shelf.tab(), "Table");
    assert!(shelf.is_text_focused());
    shelf.put_caret_in(0);
    assert!(!shelf.has("settings"));
    shelf.put_caret_in(first);
    assert_eq!(shelf.tab(), "Table");
    shelf.command("editor.table.properties");
    shelf.put_caret_in(first + 1);
    assert!(!shelf.has("settings"));
    shelf.put_caret_in(0);
    shelf.strike(PANEL);
    shelf.put_caret_in(first);
    shelf.put_caret_in(0);
    assert_eq!(shelf.tab(), "Page");
    finish(&mut shelf);
}

#[gpui::test]
fn a_formula_and_a_direction_are_set_in_the_tab(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, first) = open(&folder, cx);
    for (block, number) in [(first, "3"), (first + 3, "4")] {
        shelf.put_caret_in(block);
        shelf.strike(number);
    }
    shelf.put_caret_in(first + 6);
    shelf.command("editor.table.formula");
    shelf.cx.simulate_input("=sum(");
    shelf.strike("enter");
    assert!(shelf.has("formula-refused"));
    shelf.cx.simulate_input("above)");
    assert!(!shelf.has("formula-refused"));
    shelf.strike("enter");
    assert_eq!(shelf.table().formula, "=SUM(ABOVE)");
    let result = shelf.on_page(|page| {
        let block = page.document().block_at(first + 6).unwrap();
        block.text().unwrap().as_str().to_owned()
    });
    assert_eq!(result, "7");
    assert_eq!(shelf.block_with_caret(), first + 6);
    shelf.point_and_click("table-field-Text direction");
    shelf.strike("down enter");
    assert_eq!(shelf.table().direction, TextDirection::Upwards);
    shelf.put_caret_in(first);
    assert_eq!(shelf.table().direction, TextDirection::Across);
    assert_eq!(shelf.table().formula, "");
    finish(&mut shelf);
}

#[gpui::test]
fn the_borders_come_into_sight_when_they_are_asked_for(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, _) = open(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(450.0)));
    shelf.command("editor.table.look");
    let top = shelf.area("settings-form").unwrap().top();
    let heading = shelf.area("section-BORDERS").unwrap().top();
    assert!((heading - top).abs() < px(2.0), "{heading} {top}");
    let before = shelf.written();
    shelf.strike("t");
    assert_eq!(shelf.written(), before);
    finish(&mut shelf);
}
