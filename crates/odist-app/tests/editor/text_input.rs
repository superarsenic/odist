use crate::desk::Desk;
use gpui::{Modifiers, MouseButton, PlatformInputHandler, TestAppContext, px};
use odist_app::editor::Page;
use odist_core::Selection;
use odist_layout::{FrameRequest, Overlays, Palette};
use odist_scene::{Color, Fill, Layer};

fn input_lines(desk: &mut Desk) -> Vec<Fill> {
    let palette = Palette {
        page: Color::WHITE,
        text: Color::BLACK,
        caret: Color::BLACK,
        selection: Color::BLACK,
        matches: Color::BLACK,
        unknown_words: Color::BLACK,
        line_numbers: Color::BLACK,
    };
    let request = FrameRequest {
        origin: odist_scene::Point { x: 0.0, y: 0.0 },
        scale: 1.0,
        palette: &palette,
        overlays: Overlays::default(),
    };
    desk.page(|page| {
        let frame = page.layout().frame(&request);
        frame.layer(Layer::Input).fills.clone()
    })
}

#[gpui::test]
fn typed_text_enters_the_document_and_can_be_undone(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["river"], cx);
    desk.press("end s space");
    assert_eq!(desk.text(), "rivers ");
    desk.press("backspace backspace enter");
    desk.write("👩‍🚀");
    assert_eq!(desk.text(), "river\n👩‍🚀");
    desk.press("backspace");
    assert_eq!(desk.text(), "river\n");
    desk.press("ctrl-z ctrl-z ctrl-z ctrl-z ctrl-z ctrl-z");
    assert_eq!(desk.text(), "river");
}

#[gpui::test]
fn composed_text_waits_outside_the_document(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("right");
    desk.compose("に", 1);
    desk.compose("にほ", 1);
    assert_eq!(desk.text(), "ab");
    assert_eq!(desk.composed().as_deref(), Some("にほ"));
    assert_eq!(desk.marked(), Some(1..3));
    assert_eq!(desk.selected(), 2..2);
    let shown = desk.platform(|input| input.text_for_range(0..9, &mut None));
    assert_eq!(shown.as_deref(), Some("aにほb"));
    desk.write("日本");
    assert_eq!(desk.text(), "a日本b");
    assert_eq!((desk.composed(), desk.marked()), (None, None));
    assert_eq!(desk.selected(), 3..3);
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "ab");
}

#[gpui::test]
fn a_cancelled_composition_leaves_nothing_behind(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("shift-right");
    desk.write("");
    assert_eq!(desk.text(), "ab");
    desk.press("right");
    let cancels: [fn(&mut Desk); 3] = [
        |desk| desk.write(""),
        |desk| desk.compose("", 0),
        |desk| {
            let marked = desk.marked();
            desk.platform(|input| input.replace_text_in_range(marked, ""));
        },
    ];
    for cancel in cancels {
        desk.compose("か", 1);
        cancel(&mut desk);
        assert_eq!((desk.text().as_str(), desk.composed()), ("ab", None));
        assert_eq!(desk.selected(), 1..1);
    }
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "ab");
}

#[gpui::test]
fn composing_replaces_the_selection_across_paragraphs(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.press("right shift-right shift-right shift-right shift-right");
    desk.compose("´", 1);
    assert_eq!(desk.text(), "owo");
    desk.write("é");
    assert_eq!(desk.text(), "oéwo");
    desk.press("ctrl-z ctrl-z");
    assert_eq!(desk.text(), "one\ntwo");
}

#[gpui::test]
fn places_count_in_utf_16_between_emoji_and_arabic(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["🐉سلام👍🏽"], cx);
    desk.press("ctrl-end");
    assert_eq!(desk.selected(), 10..10);
    desk.platform(|input| input.replace_text_in_range(Some(2..4), "🎲"));
    assert_eq!(desk.text(), "🐉🎲ام👍🏽");
    assert_eq!(desk.selected(), 4..4);
    desk.compose("🏰x", 2);
    assert_eq!(desk.marked(), Some(4..7));
    assert_eq!(desk.selected(), 6..6);
    desk.platform(|input| {
        input.replace_and_mark_text_in_range(Some(7..8), "م", None);
    });
    assert_eq!(desk.text(), "🐉🎲م👍🏽");
    assert_eq!(desk.marked(), Some(4..5));
    let mut adjusted = None;
    let part = desk.platform(|input| input.text_for_range(1..3, &mut adjusted));
    assert_eq!(part.as_deref(), Some("🐉"));
    assert_eq!(adjusted, Some(0..2));
}

#[gpui::test]
fn the_candidate_window_stands_at_the_composed_text(cx: &mut TestAppContext) {
    let long = "The river ran straight through the city, and nobody remembers why. ".repeat(4);
    let mut desk = Desk::new(&[&long, "second"], cx);
    let first_line = desk.candidates();
    desk.press("down");
    let second_line = desk.candidates();
    assert!(second_line.top() >= first_line.bottom() - px(1.0));
    desk.press("ctrl-end");
    let caret = desk.candidates();
    assert!(caret.top() > second_line.top());
    desk.compose("abc", 3);
    let composing = desk.candidates();
    assert_eq!(composing.top(), caret.top());
    assert!((composing.left() - caret.left()).abs() < px(0.1));
    let cursor = desk.bounds(9..9);
    assert_eq!(cursor.top(), caret.top());
    assert!(cursor.left() > caret.left() + px(10.0));
}

#[gpui::test]
fn composed_text_is_underlined(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    assert!(input_lines(&mut desk).is_empty());
    desk.compose("xyz", 3);
    let composed = desk.bounds(0..3);
    let [line] = input_lines(&mut desk)[..] else {
        panic!("the composed text has not one line");
    };
    let width = f32::from(composed.size.width);
    assert!((line.area.width - width).abs() < 3.0, "{line:?} {width}");
    assert!(line.area.height < 3.0);
    desk.write("xyz");
    assert!(input_lines(&mut desk).is_empty());
}

#[gpui::test]
fn commands_wait_for_the_end_of_the_composition(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.press("right");
    desk.compose("か", 1);
    desk.press("left enter backspace ctrl-z shift-end");
    assert_eq!(desk.text(), "ab");
    assert_eq!(desk.composed().as_deref(), Some("か"));
    desk.write("か");
    assert_eq!(desk.text(), "aかb");
}

#[gpui::test]
fn a_click_keeps_the_composed_text_once(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["abcd"], cx);
    let place = desk.after(4);
    desk.compose("xy", 2);
    desk.cx
        .simulate_mouse_down(place, MouseButton::Left, Modifiers::default());
    assert!(!desk.accepts_input());
    desk.write("xy");
    assert_eq!(desk.text(), "xyabcd");
    desk.cx.update(|window, _| window.refresh());
    assert!(desk.accepts_input());
    desk.write("xy");
    assert_eq!(desk.text(), "xyabxycd");
}

#[gpui::test]
fn unmarking_keeps_the_composed_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.compose("한", 1);
    desk.platform(PlatformInputHandler::unmark_text);
    assert_eq!((desk.text().as_str(), desk.composed()), ("한", None));
    desk.platform(PlatformInputHandler::unmark_text);
    assert_eq!(desk.text(), "한");
}

#[gpui::test]
fn the_mouse_sets_the_caret_and_selects(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one two 🐉 three"], cx);
    let place = desk.after(7);
    let none = Modifiers::default();
    desk.cx.simulate_click(place, none);
    assert_eq!(desk.selected(), 7..7);
    let index = desk.platform(|input| input.character_index_for_point(place));
    assert_eq!(index, Some(7));
    let end = desk.after(10);
    desk.cx.simulate_mouse_down(place, MouseButton::Left, none);
    desk.cx.simulate_mouse_move(end, MouseButton::Left, none);
    desk.cx.simulate_mouse_up(end, MouseButton::Left, none);
    assert_eq!(desk.selected(), 7..10);
    let Selection { anchor, caret } = desk.page(Page::selection);
    assert!(anchor.offset < caret.offset);
}
