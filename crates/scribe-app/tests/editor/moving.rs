use crate::desk::Desk;
use gpui::{TestAppContext, px};
use scribe_app::editor::Page;
use scribe_core::Position;

fn caret_x(desk: &mut Desk) -> f32 {
    let caret = desk.page(Page::selection).caret;
    let mut x = None;
    desk.change(|page| x = page.layout_mut().caret_x(caret));
    x.unwrap()
}

fn caret_area(desk: &mut Desk) -> scribe_scene::Rectangle {
    let caret = desk.page(Page::selection).caret;
    let mut area = None;
    desk.change(|page| area = page.layout_mut().caret_rectangle(caret));
    area.unwrap()
}

#[gpui::test]
fn up_and_down_keep_the_place_across_the_line(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["first line of text", "ab", "third line of text"], cx);
    desk.put_caret(0, 12);
    let start = caret_x(&mut desk);
    desk.press("down");
    assert_eq!(desk.caret(), (1, 2));
    desk.press("down");
    assert_eq!(desk.caret().0, 2);
    assert!((caret_x(&mut desk) - start).abs() < 6.0);
    desk.press("up up");
    assert_eq!(desk.caret(), (0, 12));
}

#[gpui::test]
fn control_and_the_vertical_arrows_move_by_paragraph(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two", "three"], cx);
    desk.put_caret(1, 2);
    desk.press("ctrl-up");
    assert_eq!(desk.caret(), (1, 0));
    desk.press("ctrl-up ctrl-up");
    assert_eq!(desk.caret(), (0, 0));
    desk.press("ctrl-down ctrl-down");
    assert_eq!(desk.caret(), (2, 0));
    desk.press("ctrl-down");
    assert_eq!(desk.caret(), (2, 5));
    desk.press("ctrl-shift-up ctrl-shift-up");
    assert_eq!((desk.anchor(), desk.caret()), ((2, 5), (1, 0)));
    desk.press("ctrl-shift-down");
    assert_eq!((desk.anchor(), desk.caret()), ((2, 5), (2, 0)));
}

#[gpui::test]
fn a_page_down_moves_text_and_caret_together(cx: &mut TestAppContext) {
    let paragraphs = vec!["The river ran."; 200];
    let mut desk = Desk::new(&paragraphs, cx);
    desk.press("down down");
    let before = caret_area(&mut desk);
    desk.press("pagedown");
    let (first, _) = desk.caret();
    assert!(first > 5, "{first}");
    assert!((caret_area(&mut desk).y - before.y).abs() < before.height);
    desk.press("shift-pagedown");
    assert_eq!(desk.anchor().0, first);
    assert!(desk.caret().0 > first);
    desk.press("pageup pageup");
    assert_eq!(desk.page(|page| page.layout().top()), 0.0);
    assert!(desk.caret().0 <= 2);
}

#[gpui::test]
fn select_all_and_the_ends_of_the_document(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.press("ctrl-a");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (1, 3)));
    desk.press("left");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (0, 0)));
    desk.press("ctrl-shift-end");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (1, 3)));
}

#[gpui::test]
fn the_arrows_follow_the_screen_in_right_to_left_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["שלום עולם", "abc", "ab של cd"], cx);
    desk.press("left");
    assert_eq!(desk.caret(), (0, 1));
    desk.press("right");
    assert_eq!(desk.caret(), (0, 0));
    desk.press("ctrl-left");
    assert_ne!(desk.caret(), (0, 0));
    desk.press("ctrl-right");
    assert_eq!(desk.caret(), (0, 0));
    desk.press("shift-left shift-left");
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (0, 2)));
    desk.press("right");
    assert_eq!(desk.caret(), (0, 0));

    desk.put_caret(0, 9);
    desk.press("left");
    assert_eq!(desk.caret(), (1, 0));
    desk.press("right");
    assert_eq!(desk.caret(), (1, 1));

    desk.put_caret(2, 0);
    let mut x = caret_x(&mut desk);
    for _ in 0..8 {
        desk.press("right");
        let reached = caret_x(&mut desk);
        assert!(reached >= x - 0.5);
        x = reached;
    }
    assert_eq!(desk.caret(), (2, 8));
}

#[gpui::test]
fn the_caret_stays_in_view_and_scrolling_away_is_not_undone(cx: &mut TestAppContext) {
    let paragraphs = vec!["several words that fill more than one line of a narrow window "; 600];
    let long: Vec<String> = paragraphs.iter().map(|text| text.repeat(3)).collect();
    let long: Vec<&str> = long.iter().map(String::as_str).collect();
    let mut desk = Desk::new(&long, cx);
    desk.put_caret(300, 0);
    desk.cx.run_until_parked();
    let caret = caret_area(&mut desk);
    let height = desk.cx.update(|window, _| window.viewport_size().height);
    assert!(caret.y >= 0.0 && px(caret.bottom()) <= height);
    let mut desk = Desk::new(&long, cx);
    desk.put_caret(300, 0);
    desk.change(|page| page.layout_mut().scroll_to(0.0));
    desk.cx.run_until_parked();
    assert_eq!(desk.page(|page| page.layout().top()), 0.0);
    let caret: Position = desk.page(Page::selection).caret;
    assert_eq!(caret.offset.0, 0);
}

#[gpui::test]
fn up_and_down_return_to_the_same_place_across_a_shorter_line(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["first line of text", "ab", "second line of text"], cx);
    desk.put_caret(0, 12);
    let start = caret_x(&mut desk);
    desk.press("down");
    assert_eq!(desk.caret(), (1, 2));
    desk.press("down");
    assert_eq!(desk.caret().0, 2);
    assert!((caret_x(&mut desk) - start).abs() < 12.0);
    desk.press("up up");
    assert_eq!(desk.caret(), (0, 12));
    desk.press("down left down");
    assert_eq!(desk.caret().0, 2);
    assert!(caret_x(&mut desk) < start - 12.0);
}
