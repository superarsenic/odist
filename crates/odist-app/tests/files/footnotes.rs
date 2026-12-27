use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use crate::vim::in_vim;
use gpui::{Modifiers, TestAppContext};
use std::time::Duration;

impl Shelf {
    fn mark_count(&mut self) -> usize {
        self.view(|view, _, _| view.page().document().footnote_marks().len())
    }

    fn blocks(&mut self) -> usize {
        self.view(|view, _, _| view.page().document().blocks().count())
    }
}

#[gpui::test]
fn footnotes_are_written_and_followed_from_the_keyboard_in_vim_mode(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("iOne sentence. Another sentence.\nA second paragraph.\u{1b}gg12l");
    assert_eq!(shelf.caret(), (0, 12));
    shelf.feed(" if");
    assert_eq!(shelf.caret(), (2, 0));
    shelf.feed("iThe first note.\u{1b}");
    assert_eq!(shelf.caret().0, 2);
    shelf.feed("d\u{1b}");
    assert_eq!(shelf.caret().0, 2);
    shelf.feed("\u{1b}");
    assert_eq!(shelf.caret().0, 0);
    shelf.feed("$ if");
    shelf.feed("iThe second note\nin two paragraphs.\u{1b}\u{1b}");
    assert_eq!(shelf.caret().0, 0);
    shelf.feed("j$ if");
    shelf.feed("iThe third.\u{1b}\u{1b}");
    assert_eq!(shelf.mark_count(), 3);
    shelf.feed("gg]f");
    assert_eq!(shelf.caret(), (0, 13));
    shelf.feed("2]f");
    assert_eq!(shelf.caret(), (1, 19));
    shelf.feed("[f");
    assert_eq!(shelf.caret(), (0, 32));
    shelf.feed(" ig");
    assert_eq!(shelf.caret(), (3, 0));
    shelf.feed(" ig");
    assert_eq!(shelf.caret().0, 0);
    shelf.feed("gg2]fx");
    assert_eq!((shelf.mark_count(), shelf.blocks()), (2, 4));
    shelf.feed("u");
    assert_eq!((shelf.mark_count(), shelf.blocks()), (3, 6));
    shelf.feed("ggyyp");
    assert_eq!(shelf.mark_count(), 5);
    shelf.feed("dd");
    assert_eq!(shelf.mark_count(), 3);
    finish(&mut shelf);
}

#[gpui::test]
fn pointing_at_a_mark_shows_its_note(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.open("One");
    shelf.command("editor.footnote.insert");
    let mark = |shelf: &mut Shelf| {
        shelf.view(|view, _, cx| {
            let (_, place) = view.page().document().footnote_marks()[0];
            let area = view.step(cx, |page| page.layout_mut().footnote_mark_area(place));
            view.in_window(area.unwrap()).center()
        })
    };
    let point_at_it = |shelf: &mut Shelf| {
        let place = mark(shelf);
        shelf.cx.simulate_mouse_move(place, None, Modifiers::none());
        shelf
            .cx
            .executor()
            .advance_clock(Duration::from_millis(600));
        shelf.cx.run_until_parked();
    };
    point_at_it(&mut shelf);
    assert!(!shelf.has("text-tip"));
    shelf.write("What it says");
    point_at_it(&mut shelf);
    assert!(shelf.has("text-tip"));
    let main = shelf.main_window();
    let text = shelf.cx.read(|cx| main.read(cx).shown_text_tip().cloned());
    assert_eq!(text.as_deref(), Some("What it says"));
    finish(&mut shelf);
}
