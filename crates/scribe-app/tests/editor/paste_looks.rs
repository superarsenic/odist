use crate::desk::{Desk, after_a_paragraph};
use gpui::{Modifiers, TestAppContext};
use scribe_app::editor::{Aids, Notice};
use scribe_app::platform::{MemoryClipboard, clipboard, use_clipboard};
use scribe_core::{Look, Marks, StyleRef};
use scribe_interchange::{MAX_HTML_BYTES, PasteLook};
use std::cell::RefCell;
use std::rc::Rc;

const LARGE: &str = "<p style='font-family:\"Comic Neue\",sans-serif;font-size:20px'>a<b>b</b></p>";

impl Desk {
    fn copy_html(&mut self, html: &str, text: Option<&str>) {
        let copied = MemoryClipboard::holding(Some(html), text);
        self.cx.update(|_, cx| use_clipboard(copied, cx));
    }

    fn paste_look(&mut self) -> Option<PasteLook> {
        self.view.read_with(&self.cx, |view, _| view.paste_look())
    }

    fn last_marks(&mut self) -> Marks {
        self.marks(0).pop().unwrap().1
    }

    fn has_bar(&mut self) -> bool {
        self.cx.run_until_parked();
        self.cx.debug_bounds("paste-bar").is_some()
    }

    fn click(&mut self, name: &'static str) {
        self.cx.run_until_parked();
        let area = self.cx.debug_bounds(name).unwrap();
        self.cx.simulate_click(area.center(), Modifiers::none());
        self.cx.run_until_parked();
    }

    fn tap_control(&mut self) {
        self.cx.simulate_modifiers_change(Modifiers::control());
        self.cx.simulate_modifiers_change(Modifiers::none());
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn pasted_text_switches_between_its_looks(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.write("typed ");
    desk.copy_html(LARGE, Some("ab"));
    desk.press("ctrl-v");
    assert_eq!(desk.text(), "typed ab");
    assert_eq!(desk.paste_look(), Some(PasteLook::Mine));
    assert_eq!(desk.looks(0), [(7, Look::default()), (1, Look::BOLD)]);

    desk.click("paste-Original look");
    assert_eq!(desk.text(), "typed ab");
    let marks = desk.last_marks();
    assert_eq!(marks.size_tenths, Some(150));
    assert_eq!(marks.font.as_deref(), Some("Comic Neue"));
    assert_eq!(desk.marks(0)[0], (6, Marks::default()));
    desk.click("paste-Text only");
    assert_eq!(desk.looks(0), [(8, Look::default())]);
    desk.click("paste-My styles");
    assert_eq!(desk.last_marks().look, Look::BOLD);

    desk.press("ctrl-z");
    assert_eq!(desk.text(), "typed ");
    assert_eq!(desk.paste_look(), None);
}

#[gpui::test]
fn the_bar_closes_when_the_text_or_the_caret_changes(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.copy_html(LARGE, Some("ab"));
    for keys in ["left", "x", "escape"] {
        desk.press("ctrl-alt-v");
        assert_eq!(desk.paste_look(), Some(PasteLook::Original));
        assert!(desk.has_bar());
        desk.press(keys);
        assert!(!desk.has_bar(), "{keys}");
    }
}

#[gpui::test]
fn control_alone_leads_into_the_bar(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.copy_html(LARGE, Some("ab"));
    desk.cx.simulate_modifiers_change(Modifiers::control());
    desk.press("ctrl-v");
    desk.cx.simulate_modifiers_change(Modifiers::none());
    desk.press("right");
    assert_eq!(desk.paste_look(), Some(PasteLook::Mine));

    desk.tap_control();
    desk.press("right right");
    assert_eq!(desk.paste_look(), Some(PasteLook::Plain));
    desk.press("left");
    assert_eq!(desk.paste_look(), Some(PasteLook::Original));
    desk.press("tab shift-tab");
    assert_eq!(desk.paste_look(), Some(PasteLook::Original));
    desk.press("enter");
    assert!(!desk.has_bar());
    desk.press("x");
    assert_eq!(desk.text(), "abx");
}

#[gpui::test]
fn control_with_another_key_stays_in_the_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.copy_html(LARGE, Some("ab"));
    desk.press("ctrl-v");
    desk.cx.simulate_modifiers_change(Modifiers::control());
    desk.press("ctrl-c");
    desk.cx.simulate_modifiers_change(Modifiers::none());
    desk.press("c");
    assert_eq!(desk.text(), "abc");
}

#[gpui::test]
fn looks_are_offered_only_for_what_the_styles_lack(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["title"], cx);
    desk.press("end");
    desk.copy_html("<p>bare <b>bold</b></p>", None);
    desk.press("ctrl-alt-v");
    assert_eq!(desk.text(), "titlebare bold");
    assert_eq!(desk.paste_look(), None);
    desk.copy_html(LARGE, Some("ab"));
    desk.press("ctrl-shift-v");
    assert_eq!(desk.text(), "titlebare boldab");
    assert_eq!(desk.paste_look(), None);
}

#[gpui::test]
fn the_original_look_can_be_the_usual_one(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.cx.update(|_, cx| {
        cx.set_global(Aids {
            keeps_pasted_look: true,
            ..Aids::default()
        });
    });
    desk.copy_html(LARGE, Some("ab"));
    desk.press("ctrl-v");
    assert_eq!(desk.last_marks().size_tenths, Some(150));
}

#[gpui::test]
fn a_table_of_another_program_is_pasted_as_a_table(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.copy_html(
        "<h2>Title</h2><table><tr><td rowspan=2>a</td><td><b>b</b></td></tr>\
         <tr><td>c<table><tr><td>in</td></tr></table></td></tr></table><p>end</p>",
        Some("fallback"),
    );
    desk.press("ctrl-v");
    desk.page(|page| {
        let document = page.document();
        let first = document.blocks().next().unwrap();
        assert_eq!(first.style, StyleRef::Heading(2));
        let cell = document.block_at(1).unwrap().id;
        let table = document.table_at(cell).unwrap();
        assert_eq!((table.row_count(), table.column_count()), (2, 2));
        assert_eq!(document.block_at(4).unwrap().text().unwrap().as_str(), "in");
    });
}

#[gpui::test]
fn copied_cells_come_back_as_cells(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(after_a_paragraph("a\tb\nc\td"), cx);
    desk.select((1, 0), (4, 0));
    desk.press("ctrl-c");
    let html = desk.cx.update(|_, cx| clipboard(cx).unwrap().read(cx).html);
    assert!(html.unwrap().contains("<table"));
    desk.put_caret(0, 6);
    desk.press("ctrl-v");
    let tables = desk.page(|page| {
        let document = page.document();
        let roots = document.roots().iter();
        roots
            .filter(|root| document.table(**root).is_some())
            .count()
    });
    assert_eq!(tables, 2);
}

#[gpui::test]
fn much_text_is_read_in_the_background_and_lands_at_the_caret(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ad"], cx);
    let told = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&told);
    let _told = desk.cx.update(|_, cx| {
        cx.subscribe(&desk.view, move |_, notice: &Notice, _| {
            heard.borrow_mut().push(notice.clone());
        })
    });
    let many = "word ".repeat(60_000);
    desk.copy_html(&format!("<p>{many}end</p>"), None);
    desk.put_caret(0, 1);
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    let text = desk.text();
    assert!(text.starts_with("aword word") && text.ends_with("word endd"));
    assert!(told.borrow().is_empty());
}

#[gpui::test]
fn what_could_not_be_pasted_is_told(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    let told = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&told);
    let _told = desk.cx.update(|_, cx| {
        cx.subscribe(&desk.view, move |_, notice: &Notice, _| {
            heard.borrow_mut().push(notice.clone());
        })
    });
    let too_much = " ".repeat(MAX_HTML_BYTES + 1);
    desk.copy_html(&too_much, None);
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    assert_eq!(desk.text(), "");
    desk.copy_html(&too_much, Some("text"));
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    assert_eq!(desk.text(), "text");
    desk.copy_html("<p>a<img src='https://example.com/a.png'>b</p>", None);
    desk.press("ctrl-v");
    assert_eq!(
        *told.borrow(),
        [
            Notice::NotPasted,
            Notice::PastedAsText,
            Notice::PicturesLeftOut
        ]
    );
}
