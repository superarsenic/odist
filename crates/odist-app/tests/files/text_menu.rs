use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{Bounds, Modifiers, MouseButton, Pixels, TestAppContext, px, size};
use odist_core::Selection;

impl Shelf {
    fn cell_of(&mut self, block: usize) -> Bounds<Pixels> {
        self.view(|view, _, _| {
            let document = view.page().document();
            let id = document.block_at(block).unwrap().id;
            let table = document.table_at(id).unwrap();
            let cell = document.cell_holding(&table, id).unwrap().id;
            view.in_window(view.page().layout().cell_areas(cell)[0])
        })
    }

    fn right_click(&mut self, block: usize) {
        let place = self.cell_of(block).center();
        self.cx
            .simulate_mouse_down(place, MouseButton::Right, Modifiers::none());
        self.cx
            .simulate_mouse_up(place, MouseButton::Right, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn selection_now(&mut self) -> Selection {
        self.on_page(|page| page.selection())
    }
}

fn open(folder: &TestFolder, cx: &mut TestAppContext) -> (Shelf, usize) {
    folder.write("One", "text");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(1000.0)));
    shelf.command("editor.table.insert");
    let first = shelf.block_with_caret();
    (shelf, first)
}

const ROW_BELOW: &str = "option-editor.table.rowBelow";

fn go_into_the_submenu_with(shelf: &mut Shelf, option: &'static str) {
    for _ in 0..20 {
        shelf.strike("down");
        if shelf.has(option) {
            break;
        }
    }
    shelf.strike("right");
}

#[gpui::test]
fn a_right_click_keeps_the_selection_it_lands_on(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, first) = open(&folder, cx);
    shelf.select_blocks(first, first + 4);
    let selected = shelf.selection_now();
    shelf.right_click(first + 3);
    assert!(shelf.has("option-editor.table.caption"));
    assert_eq!(shelf.selection_now(), selected);
    shelf.strike("escape");
    assert!(!shelf.has("option-editor.table.caption"));
    shelf.right_click(first + 8);
    assert!(shelf.selection_now().is_empty());
    assert_eq!(shelf.block_with_caret(), first + 8);
    finish(&mut shelf);
}

#[gpui::test]
fn the_menu_changes_the_table_that_was_clicked(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, first) = open(&folder, cx);
    let rows = |shelf: &mut Shelf| {
        shelf.on_page(|page| {
            let table = page.document().table_around(page.selection());
            table.unwrap().row_count()
        })
    };
    shelf.right_click(first + 1);
    go_into_the_submenu_with(&mut shelf, ROW_BELOW);
    shelf.point_and_click(ROW_BELOW);
    assert_eq!(rows(&mut shelf), 4);
    assert!(!shelf.has("option-editor.table.caption"));
    shelf.strike("shift-f10");
    assert!(shelf.has("option-editor.table.caption"));
    finish(&mut shelf);
}

#[gpui::test]
fn outside_tables_the_menu_offers_a_new_one(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, _) = open(&folder, cx);
    shelf.select_blocks(0, 0);
    shelf.strike("menu");
    assert!(shelf.has("option-editor.table.insertSized"));
    assert!(!shelf.has("option-editor.table.caption"));
    finish(&mut shelf);
}
