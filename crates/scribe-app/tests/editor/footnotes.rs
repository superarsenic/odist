use crate::desk::Desk;
use gpui::{Modifiers, TestAppContext};
use scribe_app::editor::{LinkEvent, Target};
use scribe_commands::Condition;
use std::cell::RefCell;
use std::rc::Rc;

fn with_a_note(cx: &mut TestAppContext) -> Desk {
    let mut desk = Desk::new(&["one two", "three"], cx);
    desk.put_caret(0, 3);
    assert!(desk.meets(Condition::CanHoldFootnote));
    assert!(!desk.meets(Condition::CanFollowFootnote));
    desk.run("editor.footnote.insert");
    desk
}

impl Desk {
    fn mark_count(&mut self) -> usize {
        self.page(|page| page.document().footnote_marks().len())
    }
}

#[gpui::test]
fn a_footnote_is_written_below_the_text_and_left_with_escape(cx: &mut TestAppContext) {
    let mut desk = with_a_note(cx);
    assert!(!desk.meets(Condition::CanHoldFootnote));
    desk.write("first");
    assert_eq!(desk.text(), "one\u{fffc} two\nthree\nfirst");
    assert_eq!(desk.caret(), (2, 5));
    desk.press("escape");
    assert_eq!(desk.caret(), (0, 4));
    desk.run("editor.footnote.follow");
    assert_eq!(desk.caret(), (2, 0));
    desk.run("editor.footnote.follow");
    assert_eq!(desk.caret(), (0, 4));
    desk.put_caret(0, 3);
    assert!(desk.meets(Condition::CanFollowFootnote));
    desk.put_caret(1, 0);
    assert!(!desk.meets(Condition::CanFollowFootnote));
    desk.press("escape");
    assert_eq!(desk.caret(), (1, 0));
}

#[gpui::test]
fn undo_takes_the_mark_with_its_note_and_brings_back_the_caret(cx: &mut TestAppContext) {
    let mut desk = with_a_note(cx);
    desk.run("editor.undo");
    assert_eq!((desk.mark_count(), desk.caret()), (0, (0, 3)));
    assert_eq!(desk.text(), "one two\nthree");
    desk.run("editor.redo");
    assert_eq!((desk.mark_count(), desk.caret()), (1, (2, 0)));
}

#[gpui::test]
fn escape_keeps_a_selection_and_a_composition_in_a_note(cx: &mut TestAppContext) {
    let mut desk = with_a_note(cx);
    desk.write("first");
    desk.select((2, 0), (2, 3));
    desk.press("escape");
    assert_eq!(desk.caret(), (2, 3));
    desk.put_caret(2, 5);
    desk.compose("ka", 2);
    desk.press("escape");
    assert_eq!(desk.caret().0, 2);
}

#[gpui::test]
fn a_mark_shows_its_note_and_leads_to_it(cx: &mut TestAppContext) {
    let mut desk = with_a_note(cx);
    desk.write("first");
    let pointed = Rc::new(RefCell::new(Vec::new()));
    let told = Rc::clone(&pointed);
    desk.cx.update(|_, cx| {
        cx.subscribe(&desk.view, move |_, event: &LinkEvent, _| {
            if let LinkEvent::PointedAt(pointed) = event {
                let target = pointed.as_ref().map(|pointed| pointed.target.clone());
                told.borrow_mut().push(target);
            }
        })
        .detach();
    });
    let held = desk.cx.read(Modifiers::secondary_key);
    let [outside, mark] = [1, 3].map(|at| desk.middle_of(at));
    desk.move_to(outside, None);
    assert!(pointed.borrow().is_empty());
    desk.move_to(mark, None);
    let shown = pointed.borrow_mut().pop().flatten();
    assert!(matches!(shown, Some(Target::FootnoteMark { text, .. }) if text == "first"));
    desk.click_with(mark, Modifiers::none());
    assert_eq!(desk.caret().0, 0);
    desk.click_with(mark, held);
    assert_eq!(desk.caret(), (2, 0));
    let first = desk.node(2).id;
    let number = desk.view.update(&mut desk.cx, |view, cx| {
        let area = view.step(cx, |page| page.layout_mut().footnote_number_area(first));
        view.in_window(area.unwrap())
    });
    desk.move_to(number.center(), None);
    let shown = pointed.borrow_mut().pop().flatten();
    assert!(matches!(shown, Some(Target::FootnoteNumber(_))));
    desk.click_with(number.center(), Modifiers::none());
    assert_eq!(desk.caret(), (0, 4));
}

#[gpui::test]
fn a_footnote_goes_after_a_selection_and_into_a_table(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one two"], cx);
    desk.select((0, 0), (0, 3));
    desk.run("editor.footnote.insert");
    assert_eq!(desk.text(), "one\u{fffc} two\n");
    let mut desk = Desk::of_cells("a\tb", cx);
    desk.run("editor.footnote.insert");
    assert_eq!(desk.mark_count(), 1);
    desk.press("escape");
    let caret = desk.page(|page| page.selection().caret.node);
    assert!(desk.page(|page| page.document().table_at(caret).is_some()));
}

#[gpui::test]
fn a_long_note_is_shown_shortened(cx: &mut TestAppContext) {
    let mut desk = with_a_note(cx);
    desk.write(&"word ".repeat(100));
    let mark = desk.middle_of(3);
    let shown = Rc::new(RefCell::new(None));
    let told = Rc::clone(&shown);
    desk.cx.update(|_, cx| {
        cx.subscribe(&desk.view, move |_, event: &LinkEvent, _| {
            if let LinkEvent::PointedAt(Some(pointed)) = event {
                told.replace(Some(pointed.target.clone()));
            }
        })
        .detach();
    });
    desk.move_to(mark, None);
    let Some(Target::FootnoteMark { text, .. }) = shown.take() else {
        panic!("nothing is shown");
    };
    assert_eq!(text.chars().count(), 301);
    assert!(text.ends_with('…'));
}
