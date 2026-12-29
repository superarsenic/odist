use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use odist_app::editor::EditorCommand;
use odist_core::{Position, Selection};
use odist_text::synthetic_novel;

const A_LINE: f64 = 30.0;

impl Shelf {
    fn caret_place(&mut self) -> (f64, f32) {
        let caret = self.selection().caret;
        self.top_and_left_of(caret)
    }
}

#[gpui::test]
fn commands_go_to_the_column_beside(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-a");
    shelf.insert(&synthetic_novel(3000, 3).join("\n"));
    shelf.view(|view, window, cx| {
        view.with_page(window, cx, |page| {
            page.run(EditorCommand::SelectAll).unwrap();
            page.run(EditorCommand::Columns(Some(2))).unwrap();
            let second = page.document().block_at(1).unwrap().id;
            page.select(Selection::at(Position::new(second, 0)));
        });
    });
    let start = shelf.selection();
    let (top, left) = shelf.caret_place();

    shelf.command("editor.column.previous");
    assert_eq!(shelf.selection(), start);
    shelf.command("editor.column.next");
    let last = shelf.selection();
    let (top_beside, left_beside) = shelf.caret_place();
    assert!(left_beside > left + 100.0);
    assert!((top_beside - top).abs() <= A_LINE);
    shelf.command("editor.column.next");
    assert_eq!(shelf.selection(), last);
    shelf.command("editor.column.previous");
    assert_eq!(shelf.selection(), start);
    finish(&mut shelf);
}
