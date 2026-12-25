use crate::desk::Desk;
use gpui::TestAppContext;
use scribe_app::editor::Page;
use scribe_commands::Condition;
use scribe_core::{Look, StyleRef};

const PLAIN: Look = Look::BOLD.without(Look::BOLD);

#[gpui::test]
fn alt_and_a_digit_apply_headings_and_body_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["Title"], cx);
    desk.press("ctrl-1");
    assert_eq!(desk.styles(), [StyleRef::Body]);
    for level in 1..=6 {
        desk.press(&format!("alt-{level}"));
        assert_eq!(desk.styles(), [StyleRef::Heading(level)]);
    }
    desk.press("alt-0");
    assert_eq!(desk.styles(), [StyleRef::Body]);
    assert_eq!(desk.text(), "Title");
    desk.press("ctrl-z");
    assert_eq!(desk.styles(), [StyleRef::Heading(6)]);
}

#[gpui::test]
fn a_style_covers_every_selected_paragraph(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two", "three"], cx);
    desk.select((0, 1), (1, 1));
    for (keys, style) in [
        ("alt-t", StyleRef::Title),
        ("alt-shift-t", StyleRef::Subtitle),
        ("alt-q", StyleRef::Quote),
    ] {
        desk.press(keys);
        assert_eq!(desk.styles(), [style, style, StyleRef::Body]);
    }
}

#[gpui::test]
fn bold_italic_and_underline_change_the_selection_and_back(cx: &mut TestAppContext) {
    for (keys, look) in [
        ("ctrl-b", Look::BOLD),
        ("ctrl-i", Look::ITALIC),
        ("ctrl-u", Look::UNDERLINE),
    ] {
        let mut desk = Desk::new(&["abcd"], cx);
        desk.select((0, 1), (0, 3));
        desk.press(keys);
        assert_eq!(desk.looks(0), [(1, PLAIN), (2, look), (1, PLAIN)]);
        assert_eq!((desk.anchor(), desk.caret()), ((0, 1), (0, 3)));
        assert_eq!(desk.page(Page::look), look);
        desk.press(keys);
        assert_eq!(desk.looks(0), [(4, PLAIN)]);
        desk.press("ctrl-z");
        assert_eq!(desk.looks(0), [(1, PLAIN), (2, look), (1, PLAIN)]);
    }
}

#[gpui::test]
fn a_look_chosen_without_a_selection_is_for_what_is_typed_next(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("end ctrl-b ctrl-i");
    let both = Look::BOLD.with(Look::ITALIC);
    assert_eq!(desk.page(Page::look), both);
    assert!(!desk.page(|page| page.meets(Condition::CanUndo)));
    desk.press("c d ctrl-b ctrl-i e");
    assert_eq!(desk.looks(0), [(2, PLAIN), (2, both), (1, PLAIN)]);
}

#[gpui::test]
fn a_chosen_look_ends_when_the_caret_moves(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("end ctrl-b left right c");
    assert_eq!(desk.looks(0), [(3, PLAIN)]);
    desk.press("ctrl-b ctrl-z d");
    assert!(desk.looks(0).iter().all(|(_, look)| *look == PLAIN));
}

#[gpui::test]
fn composed_text_takes_the_chosen_look(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("end ctrl-b");
    desk.compose("か", 1);
    desk.write("か");
    assert_eq!(desk.looks(0), [(2, PLAIN), (1, Look::BOLD)]);
}

#[gpui::test]
fn text_composed_over_a_selection_keeps_its_look(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["abcd"], cx);
    desk.select((0, 1), (0, 3));
    desk.press("ctrl-b");
    desk.compose("´", 1);
    desk.write("é");
    assert_eq!(desk.text(), "aéd");
    assert_eq!(desk.looks(0), [(1, PLAIN), (1, Look::BOLD), (1, PLAIN)]);
}
