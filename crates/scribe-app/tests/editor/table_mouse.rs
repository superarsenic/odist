use crate::desk::Desk;
use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};
use scribe_commands::Condition;
use scribe_layout::TableBorder;

const LETTERS: &str = "aaa\tbbb\tccc\nddd\teee\tfff\nggg\thhh\tiii";

impl Desk {
    fn cell_with(&mut self, text: &str) -> Bounds<Pixels> {
        let text = text.to_owned();
        self.cx.read(|cx| {
            let view = self.view.read(cx);
            let document = view.page().document();
            let mut blocks = document.blocks();
            let block = blocks.find(|block| block.text().is_some_and(|own| own.as_str() == text));
            let block = block.unwrap().id;
            let table = document.table_at(block).unwrap();
            let cell = document.cell_holding(&table, block).unwrap().id;
            view.in_window(view.page().layout().cell_areas(cell)[0])
        })
    }

    fn width(&mut self, text: &str) -> f32 {
        self.cell_with(text).size.width.into()
    }

    fn height(&mut self, text: &str) -> f32 {
        self.cell_with(text).size.height.into()
    }

    pub fn move_to(&mut self, place: Point<Pixels>, button: Option<MouseButton>) {
        self.cx
            .simulate_mouse_move(place, button, Modifiers::none());
    }

    pub fn drag(&mut self, from: Point<Pixels>, distance: Point<Pixels>) {
        let none = Modifiers::none();
        self.cx.simulate_mouse_down(from, MouseButton::Left, none);
        self.move_to(from + distance / 2.0, Some(MouseButton::Left));
        self.move_to(from + distance, Some(MouseButton::Left));
        self.cx
            .simulate_mouse_up(from + distance, MouseButton::Left, none);
    }

    fn border_at_hand(&mut self) -> Option<TableBorder> {
        self.cx.read(|cx| self.view.read(cx).border_at_hand())
    }
}

fn right_of(cell: Bounds<Pixels>) -> Point<Pixels> {
    point(cell.right(), cell.center().y)
}

fn below(cell: Bounds<Pixels>) -> Point<Pixels> {
    point(cell.center().x, cell.bottom())
}

#[track_caller]
fn assert_near(one: f32, other: f32) {
    assert!((one - other).abs() <= 1.0, "{one} is not near {other}");
}

#[gpui::test]
fn dragging_a_border_changes_two_columns_in_one_undo_step(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    let (first, second) = (desk.width("aaa"), desk.width("bbb"));
    let border = right_of(desk.cell_with("aaa"));
    desk.drag(border, point(px(60.0), px(0.0)));
    assert_near(desk.width("aaa"), first + 60.0);
    assert_near(desk.width("bbb"), second - 60.0);
    assert_near(desk.width("ddd"), first + 60.0);
    desk.run("editor.undo");
    assert_near(desk.width("aaa"), first);
    assert!(!desk.page(|page| page.meets(Condition::CanUndo)));
}

#[gpui::test]
fn the_new_size_is_shown_before_the_button_is_released(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    let first = desk.width("aaa");
    let border = right_of(desk.cell_with("aaa"));
    desk.cx
        .simulate_mouse_down(border, MouseButton::Left, Modifiers::none());
    desk.move_to(border + point(px(40.0), px(0.0)), Some(MouseButton::Left));
    assert_near(desk.width("aaa"), first + 40.0);
    assert!(!desk.page(|page| page.meets(Condition::CanUndo)));
    desk.move_to(border + point(px(40.0), px(0.0)), None);
    assert_near(desk.width("aaa"), first);
}

#[gpui::test]
fn writing_while_a_border_is_held_lets_go_of_it(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    let first = desk.width("aaa");
    let border = right_of(desk.cell_with("aaa"));
    desk.cx
        .simulate_mouse_down(border, MouseButton::Left, Modifiers::none());
    let pulled = border + point(px(40.0), px(0.0));
    desk.move_to(pulled, Some(MouseButton::Left));
    desk.write("x");
    desk.cx
        .simulate_mouse_up(pulled, MouseButton::Left, Modifiers::none());
    assert!(desk.text().contains("xaaa"));
    assert_near(desk.width("xaaa"), first);
}

#[gpui::test]
fn dragging_the_line_below_a_row_makes_it_taller(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    let (first, second) = (desk.height("aaa"), desk.height("ddd"));
    let border = below(desk.cell_with("aaa"));
    desk.drag(border, point(px(0.0), px(40.0)));
    assert_near(desk.height("aaa"), first + 40.0);
    assert_near(desk.height("ddd"), second);
    desk.run("editor.table.distributeRows");
    assert_near(desk.height("ggg"), desk.height("aaa"));
    desk.run("editor.table.resetSizes");
    assert_near(desk.height("aaa"), first);
}

#[gpui::test]
fn a_click_on_a_border_or_a_pull_and_back_changes_nothing(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    let border = right_of(desk.cell_with("aaa"));
    desk.cx.simulate_click(border, Modifiers::none());
    let none = Modifiers::none();
    desk.cx.simulate_mouse_down(border, MouseButton::Left, none);
    desk.move_to(border + point(px(30.0), px(0.0)), Some(MouseButton::Left));
    desk.move_to(border, Some(MouseButton::Left));
    desk.cx.simulate_mouse_up(border, MouseButton::Left, none);
    assert!(!desk.page(|page| page.meets(Condition::CanUndo)));
}

#[gpui::test]
fn the_mouse_finds_borders_only_near_them(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    let cell = desk.cell_with("eee");
    desk.move_to(right_of(cell), None);
    let beside = desk.border_at_hand();
    assert!(matches!(
        beside,
        Some(TableBorder::AfterColumn { column: 1, .. })
    ));
    desk.move_to(below(cell), None);
    let under = desk.border_at_hand();
    assert!(matches!(under, Some(TableBorder::BelowRow { row: 1, .. })));
    desk.move_to(cell.center(), None);
    assert_eq!(desk.border_at_hand(), None);
}

#[gpui::test]
fn dragging_across_cells_selects_a_rectangle(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    let from = desk.cell_with("bbb").center();
    let to = desk.cell_with("fff").center();
    desk.drag(from, to - from);
    let selected = desk.page(|page| page.document().selected_cells(page.selection()).len());
    assert_eq!(selected, 4);
    desk.press("delete");
    let text = desk.text();
    assert!(text.contains("ddd") && text.contains("hhh"));
    assert!(
        ["bbb", "ccc", "eee", "fff"]
            .iter()
            .all(|gone| !text.contains(gone))
    );
}

#[gpui::test]
fn the_border_of_a_table_inside_a_cell_is_dragged(cx: &mut TestAppContext) {
    let mut desk = Desk::of_cells(LETTERS, cx);
    desk.put_caret(0, 3);
    desk.put_on_clipboard("left\tright");
    desk.run("editor.table.pasteNested");
    let (outer, left, right) = (
        desk.width("bbb"),
        desk.width("left"),
        desk.cell_with("right"),
    );
    let border = right_of(desk.cell_with("left"));
    desk.drag(border, point(px(20.0), px(0.0)));
    assert_near(desk.width("left"), left + 20.0);
    assert_near(desk.cell_with("right").right().into(), right.right().into());
    assert_near(desk.width("bbb"), outer);
}
