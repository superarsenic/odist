use crate::desk::Desk;
use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext, point, px,
};
use std::time::Duration;

const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};

fn press(desk: &mut Desk, place: Point<Pixels>, clicks: usize, modifiers: Modifiers) {
    desk.cx.simulate_event(MouseDownEvent {
        position: place,
        modifiers,
        button: MouseButton::Left,
        click_count: clicks,
        first_mouse: false,
    });
}

fn release(desk: &mut Desk, place: Point<Pixels>) {
    desk.cx.simulate_event(MouseUpEvent {
        position: place,
        modifiers: NONE,
        button: MouseButton::Left,
        click_count: 1,
    });
}

fn drag(desk: &mut Desk, place: Point<Pixels>) {
    desk.cx.simulate_mouse_move(place, MouseButton::Left, NONE);
}

#[gpui::test]
fn a_double_click_selects_a_word_and_dragging_adds_whole_words(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one two three four"], cx);
    let [one, two, three] = [1, 5, 10].map(|unit| desk.after(unit));
    press(&mut desk, two, 2, NONE);
    assert_eq!((desk.anchor(), desk.caret()), ((0, 4), (0, 7)));
    drag(&mut desk, three);
    assert_eq!((desk.anchor(), desk.caret()), ((0, 4), (0, 13)));
    drag(&mut desk, one);
    assert_eq!((desk.anchor(), desk.caret()), ((0, 7), (0, 0)));
    drag(&mut desk, two);
    assert_eq!((desk.anchor(), desk.caret()), ((0, 4), (0, 7)));
    release(&mut desk, two);
    drag(&mut desk, three);
    assert_eq!(desk.caret(), (0, 7));
}

#[gpui::test]
fn a_triple_click_selects_a_paragraph_and_dragging_adds_whole_ones(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one two", "three", "four"], cx);
    let place = desk.after(5);
    let line = desk.candidates().size.height;
    press(&mut desk, place, 3, NONE);
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (0, 7)));
    drag(&mut desk, place + point(px(0.0), line * 1.5));
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (1, 5)));
}

#[gpui::test]
fn shift_and_a_click_extend_the_selection(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one two three"], cx);
    let place = desk.after(6);
    press(&mut desk, place, 1, Modifiers::shift());
    release(&mut desk, place);
    assert_eq!((desk.anchor(), desk.caret()), ((0, 0), (0, 6)));
}

#[gpui::test]
fn dragging_below_the_window_scrolls_until_the_button_is_let_go(cx: &mut TestAppContext) {
    let paragraphs = vec!["The river ran."; 300];
    let mut desk = Desk::new(&paragraphs, cx);
    let start = desk.after(4);
    let below = point(start.x, px(700.0));
    let top = |desk: &mut Desk| desk.page(|page| page.layout().top());
    press(&mut desk, start, 1, NONE);
    drag(&mut desk, below);
    let wait = |desk: &mut Desk| {
        desk.cx.executor().advance_clock(Duration::from_millis(400));
        desk.cx.run_until_parked();
    };
    wait(&mut desk);
    let scrolled = top(&mut desk);
    let reached = desk.caret();
    assert!(scrolled > 100.0, "{scrolled}");
    assert_eq!(desk.anchor(), (0, 4));
    wait(&mut desk);
    assert!(top(&mut desk) > scrolled);
    assert!(desk.caret().0 > reached.0);
    release(&mut desk, below);
    let left = top(&mut desk);
    wait(&mut desk);
    assert_eq!(top(&mut desk), left);
    press(&mut desk, point(start.x, px(300.0)), 1, NONE);
    drag(&mut desk, point(start.x, px(-150.0)));
    wait(&mut desk);
    assert!(top(&mut desk) < left);
}
