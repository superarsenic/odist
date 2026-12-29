use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{
    Modifiers, MouseButton, MouseDownEvent, NavigationDirection, TestAppContext, point, px,
};

const BACK: &str = "alt-left";
const FORWARD: &str = "alt-right";

fn in_three_chapters(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("Two", "second");
    folder.write("Three", "third");
    in_a_chapter(folder, cx)
}

fn place(shelf: &mut Shelf) -> (String, u32) {
    shelf.cx.run_until_parked();
    let caret = shelf.selection().caret;
    (shelf.title().unwrap(), caret.offset.0)
}

fn go(shelf: &mut Shelf, keys: &str, title: &str) {
    shelf.strike(keys);
    shelf.wait_for_title(Some(title));
}

#[gpui::test]
fn back_and_forward_go_through_the_chapters_to_the_words_that_were_left(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_three_chapters(&folder, cx);
    shelf.insert("some words");
    shelf.strike("left left");
    let (first, offset) = place(&mut shelf);
    shelf.strike(BACK);
    assert_eq!(place(&mut shelf), (first.clone(), offset));
    shelf.open("Two");
    shelf.strike("end");
    shelf.open("Three");
    go(&mut shelf, BACK, "Two");
    assert_eq!(place(&mut shelf), ("Two".to_owned(), 6));
    go(&mut shelf, BACK, &first);
    assert_eq!(place(&mut shelf), (first.clone(), offset));
    go(&mut shelf, FORWARD, "Two");
    go(&mut shelf, FORWARD, "Three");
    shelf.strike(FORWARD);
    assert_eq!(place(&mut shelf).0, "Three");
    go(&mut shelf, BACK, "Two");
    shelf.open("One");
    shelf.strike(FORWARD);
    assert_eq!(place(&mut shelf).0, "One");
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_that_was_closed_opens_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_three_chapters(&folder, cx);
    shelf.open("Two");
    shelf.strike("end");
    shelf.open("One");
    shelf.open("Two");
    shelf.strike("ctrl-w");
    shelf.wait_for("the chapter closes", |shelf| {
        shelf.title().as_deref() != Some("Two")
    });
    go(&mut shelf, BACK, "Two");
    assert_eq!(place(&mut shelf), ("Two".to_owned(), 6));
    finish(&mut shelf);
}

#[gpui::test]
fn the_buttons_at_the_side_of_the_mouse_go_back_and_forward(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_three_chapters(&folder, cx);
    shelf.open("Two");
    for (direction, title) in [
        (NavigationDirection::Back, "One"),
        (NavigationDirection::Forward, "Two"),
    ] {
        shelf.cx.simulate_event(MouseDownEvent {
            button: MouseButton::Navigate(direction),
            position: point(px(400.0), px(300.0)),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        shelf.wait_for_title(Some(title));
    }
    finish(&mut shelf);
}

#[gpui::test]
fn vim_goes_back_into_the_chapter_it_came_from(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_three_chapters(&folder, cx);
    shelf.strike("ctrl-alt-shift-v escape");
    shelf.feed("ione\ntwo\nthree\u{1b}gg");
    shelf.open("Two");
    go(&mut shelf, "ctrl-o", "One");
    assert_eq!(shelf.caret().0, 0);
    shelf.strike("ctrl-o");
    assert_eq!(shelf.caret().0, 2);
    shelf.strike("ctrl-i");
    assert_eq!(shelf.caret().0, 0);
    go(&mut shelf, "ctrl-i", "Two");
    finish(&mut shelf);
}
