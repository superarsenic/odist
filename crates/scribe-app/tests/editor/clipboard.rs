use crate::desk::{Desk, after_a_paragraph};
use gpui::{App, TestAppContext};
use scribe_app::editor::Notice;
use scribe_app::platform::{Clipboard, use_clipboard};
use scribe_core::Look;
use scribe_interchange::{ClipboardContents, CopiedText};
use std::cell::RefCell;
use std::rc::Rc;

#[gpui::test]
fn text_is_cut_and_pasted(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["alpha beta"], cx);
    desk.select((0, 0), (0, 6));
    desk.press("ctrl-x");
    assert_eq!(desk.text(), "beta");
    assert_eq!(desk.clipboard().as_deref(), Some("alpha "));
    desk.press("end ctrl-v");
    assert_eq!(desk.text(), "betaalpha ");
    assert_eq!(desk.caret(), (0, 10));
}

#[gpui::test]
fn copying_leaves_the_text_and_needs_a_selection(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.press("ctrl-c ctrl-x");
    assert_eq!(desk.clipboard(), None);
    desk.press("ctrl-v");
    assert_eq!(desk.text(), "one\ntwo");
    desk.select((0, 1), (1, 2));
    desk.press("ctrl-c");
    assert_eq!(desk.clipboard().as_deref(), Some("ne\ntw"));
    assert_eq!(desk.text(), "one\ntwo");
}

#[gpui::test]
fn pasted_lines_become_paragraphs_and_one_undo_takes_them_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ad"], cx);
    desk.press("right b");
    desk.put_on_clipboard("c\r\nx\ry\nz");
    desk.press("ctrl-v");
    assert_eq!(desk.text(), "abc\nx\ny\nzd");
    assert_eq!(desk.caret(), (3, 1));
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "abd");
    desk.put_on_clipboard("c");
    desk.press("ctrl-v ctrl-shift-v e ctrl-z");
    assert_eq!(desk.text(), "abccd");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "abcd");
}

#[gpui::test]
fn pasted_text_takes_the_chosen_look(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.put_on_clipboard("bold");
    desk.press("ctrl-b ctrl-v");
    assert_eq!(desk.looks(0), [(4, Look::BOLD)]);
}

#[gpui::test]
fn nothing_is_pasted_or_copied_while_text_is_composed(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.put_on_clipboard("c");
    desk.compose("か", 1);
    desk.press("ctrl-v");
    assert_eq!(desk.text(), "ab");
    assert_eq!(desk.composed().as_deref(), Some("か"));
}

#[gpui::test]
fn text_with_tabs_fills_the_cells_of_a_table(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(after_a_paragraph("a\tb\nc\td"), cx);
    desk.put_caret(1, 0);
    desk.put_on_clipboard("1\t2\n3\t4\n");
    desk.press("ctrl-v");
    assert_eq!(desk.text(), "before\n1\n2\n3\n4");
    desk.select((1, 0), (4, 1));
    desk.press("ctrl-c");
    assert_eq!(desk.clipboard().as_deref(), Some("1\t2\n3\t4"));
    desk.put_caret(0, 0);
    desk.put_on_clipboard("1\t2\n3\t4");
    desk.press("ctrl-v");
    assert!(desk.text().starts_with("1\t2\n3\t4before"));
}

#[gpui::test]
fn a_table_that_would_become_too_large_is_left_alone_and_told(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(after_a_paragraph(&"a\tb\n".repeat(400)), cx);
    let told = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&told);
    let _told = desk.cx.update(|_, cx| {
        cx.subscribe(&desk.view, move |_, notice: &Notice, _| {
            heard.borrow_mut().push(notice.clone());
        })
    });
    desk.put_caret(2, 0);
    let before = desk.text();
    desk.put_on_clipboard(&"\t".repeat(999));
    desk.press("ctrl-v");
    assert_eq!(desk.text(), before);
    assert_eq!(*told.borrow(), [Notice::TableTooLarge]);
}

struct BrokenClipboard;

impl Clipboard for BrokenClipboard {
    fn read(&self, _: &mut App) -> ClipboardContents {
        ClipboardContents::new(None, Some("something older".into()))
    }

    fn write(&self, _: &CopiedText, _: &mut App) -> bool {
        false
    }
}

#[gpui::test]
fn a_cut_that_did_not_reach_the_clipboard_erases_nothing(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one two"], cx);
    desk.cx.update(|_, cx| use_clipboard(BrokenClipboard, cx));
    desk.select((0, 0), (0, 3));
    desk.press("ctrl-x");
    assert_eq!(desk.text().trim_end(), "one two");
}

#[gpui::test]
fn line_breaks_are_new_lines_elsewhere_and_come_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    desk.press("end shift-enter");
    desk.write("two");
    desk.press("ctrl-a ctrl-c");
    assert_eq!(desk.clipboard().as_deref(), Some("one\ntwo"));
    desk.press("ctrl-end enter ctrl-v");
    assert_eq!(desk.text(), "one\u{2028}two\none\u{2028}two");
}
