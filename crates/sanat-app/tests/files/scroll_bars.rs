use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};
use sanat_app::editor::Page;
use sanat_app::theme::scroll_bar::{SHORTEST_THUMB, STRIP};

fn in_a_long_chapter(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", &"A story that goes on and on.\n".repeat(400));
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(800.0)));
    shelf
}

impl Shelf {
    fn top(&mut self) -> f64 {
        self.on_page(|page: &Page| page.layout().top())
    }

    fn furthest(&mut self) -> f64 {
        self.on_page(|page| page.layout().content_height() - page.layout().view_height())
    }
}

#[gpui::test]
fn the_bar_follows_the_page_and_moves_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_long_chapter(&folder, cx);
    let strip = shelf.area("scroll-bar").unwrap();
    assert!(strip.right() > px(1295.0));
    shelf.strike("ctrl-home");
    let thumb = shelf.area("scroll-thumb").unwrap();
    let from_top = f32::from(thumb.top() - strip.top());
    let share = shelf.top() / shelf.furthest();
    let free = f32::from(strip.size.height - thumb.size.height);
    assert!((from_top - share as f32 * free).abs() < 1.0);
    shelf.cx.simulate_event(ScrollEvent {
        position: strip.center(),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-3000.0))),
        ..ScrollEvent::default()
    });
    assert!(shelf.top() > 2000.0);
    assert!(shelf.area("scroll-thumb").unwrap().top() > thumb.top());

    let caret = shelf.on_page(Page::selection);
    let from = shelf.area("scroll-thumb").unwrap().center();
    shelf.drag(from, point(px(-200.0), px(790.0)));
    assert!((shelf.top() - shelf.furthest()).abs() < 2.0);
    let end = shelf.area("scroll-thumb").unwrap();
    assert!((end.bottom() - strip.bottom()).abs() < px(2.0));
    shelf
        .cx
        .simulate_mouse_move(strip.center(), None, Modifiers::none());
    assert!((shelf.top() - shelf.furthest()).abs() < 2.0);

    shelf.cx.simulate_click(strip.center(), Modifiers::none());
    let share = shelf.top() / shelf.furthest();
    assert!((share - 0.5).abs() < 0.02, "{share}");
    assert_eq!(shelf.on_page(Page::selection), caret);
    shelf.strike("x");
    assert!(shelf.on_page(|page| {
        page.document()
            .first_block()
            .unwrap()
            .text()
            .unwrap()
            .as_str()
            .starts_with('x')
    }));
    finish(&mut shelf);
}

#[gpui::test]
fn the_side_panels_leave_the_bars_free(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_long_chapter(&folder, cx);
    assert!(!shelf.has("side-scroll-bar"));
    shelf.strike("ctrl-shift-f ctrl-alt-shift-l");
    let panel = shelf.area("settings-grip").unwrap();
    let strip = shelf.area("scroll-bar").unwrap();
    assert!(strip.right() <= panel.left());
    assert!(strip.right() > panel.left() - px(5.0));
    let sideways = shelf.area("side-scroll-bar").unwrap();
    assert!(sideways.left() >= shelf.area("sidebar-grip").unwrap().right());
    assert!(sideways.right() <= strip.left() + px(1.0));

    let thumb = shelf.area("side-scroll-thumb").unwrap();
    shelf.drag(thumb.center(), point(px(-1300.0), px(0.0)));
    let first = shelf.area("side-scroll-thumb").unwrap();
    assert!((first.left() - sideways.left()).abs() < px(1.0));
    shelf.drag(first.center(), point(px(1300.0), px(0.0)));
    let last = shelf.area("side-scroll-thumb").unwrap();
    assert!((last.right() - sideways.right()).abs() < px(1.0));
    finish(&mut shelf);
}

#[gpui::test]
fn a_short_document_without_pages_has_no_bar(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(1400.0)));
    assert!(!shelf.has("scroll-bar"));
    shelf.cx.simulate_resize(size(px(1300.0), px(500.0)));
    assert!(shelf.has("scroll-bar"));
    finish(&mut shelf);
}

const CHAPTERS: usize = 80;
const FIRST: &str = "chapter-Part 01";
const MIDDLE: &str = "chapter-Part 40";
const LAST: &str = "chapter-Part 80";

fn beside_many_chapters(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("Part 01", &"A story that goes on and on.\n".repeat(400));
    for number in 2..=CHAPTERS {
        folder.write(&format!("Part {number:02}"), "text");
    }
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(1300.0), px(800.0)));
    if !shelf.has("sidebar") {
        shelf.strike("ctrl-shift-f");
    }
    shelf
}

#[gpui::test]
fn the_bar_of_the_chapters_works_like_the_one_of_the_page(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = beside_many_chapters(&folder, cx);
    let list = shelf.area("chapters").unwrap();
    let opened = shelf.title();
    assert!(shelf.has(FIRST));
    assert!(!shelf.has(LAST));

    let left_end_of_strip = list.right() - px(STRIP - 1.0);
    let on_thumb = point(left_end_of_strip, list.top() + px(SHORTEST_THUMB / 2.0));
    shelf.drag(on_thumb, point(px(-100.0), px(790.0)));
    assert!(shelf.has(LAST));
    assert_eq!(shelf.title(), opened);

    let middle = point(left_end_of_strip, list.center().y);
    shelf.cx.simulate_click(middle, Modifiers::none());
    assert!(!shelf.has(FIRST));
    assert!(!shelf.has(LAST));
    assert!(shelf.has(MIDDLE));
    assert_eq!(shelf.title(), opened);

    let beside_strip = point(list.right() - px(STRIP + 3.0), list.center().y);
    shelf.drag(beside_strip, point(px(0.0), px(790.0)));
    assert!(!shelf.has(LAST));
    finish(&mut shelf);
}
