use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, MouseButton, TestAppContext, point, px, size};

const PARTS: [&str; 3] = ["Start", "Middle", "End"];

fn with_a_long_chapter(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(800.0)));
    shelf.strike("ctrl-a backspace");
    for part in PARTS {
        shelf.strike("alt-1");
        shelf.cx.simulate_input(part);
        for _ in 0..20 {
            shelf.strike("enter");
            shelf.cx.simulate_input("some words");
        }
        shelf.strike("enter");
    }
    shelf.strike("ctrl-home");
    shelf
}

impl Shelf {
    fn seen_from(&mut self) -> f64 {
        self.view(|view, _, _| view.page().layout().top())
    }

    fn caret_paragraph(&mut self) -> String {
        self.view(|view, _, _| {
            let page = view.page();
            let node = page.document().node(page.selection().caret.node).unwrap();
            node.text().unwrap().as_str().to_owned()
        })
    }
}

#[gpui::test]
fn the_sidebar_changes_between_chapters_and_minimap(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("ctrl-shift-f");
    shelf.command("view.outline.toggle");
    assert!(shelf.has("chapters") && shelf.has("outline") && !shelf.has("minimap"));
    shelf.point_and_click("tool-sideMinimap");
    assert!(shelf.has("minimap") && !shelf.has("chapters") && !shelf.has("outline"));
    shelf.point_and_click("tool-sideChapters");
    assert!(shelf.has("chapters") && shelf.has("outline") && !shelf.has("minimap"));
    shelf.command("view.minimap.toggle");
    assert!(shelf.has("minimap"));
    shelf.strike("ctrl-shift-f");
    assert!(shelf.has("chapters") && !shelf.has("minimap"));
    shelf.command("view.minimap.toggle");
    shelf.command("view.minimap.toggle");
    assert!(shelf.has("chapters") && shelf.has("outline"));
    shelf.point_and_click("tool-sideChapters");
    assert!(!shelf.has("sidebar"));
    shelf.command("view.minimap.toggle");
    shelf.strike("f11");
    assert!(!shelf.has("sidebar"));
    shelf.strike("f11");
    assert!(shelf.has("minimap"));
    shelf.point_and_click("tool-sideMinimap");
    assert!(!shelf.has("sidebar"));
    shelf.cx.simulate_input("x");
    assert!(shelf.written().contains('x'));
    finish(&mut shelf);
}

#[gpui::test]
fn the_band_follows_the_text_and_the_mouse_moves_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_long_chapter(&folder, cx);
    shelf.command("view.minimap.toggle");
    let [start, middle, end] =
        ["map-Start", "map-Middle", "map-End"].map(|title| shelf.area(title).unwrap());
    assert!(start.top() < middle.top() && middle.top() < end.top());
    let first = shelf.area("map-band").unwrap();
    assert!(first.top() <= start.top() && first.bottom() < end.top());
    let caret = shelf.caret_paragraph();
    shelf.point_and_click("map-End");
    let reached = shelf.seen_from();
    assert!(reached > 0.0);
    assert_eq!(shelf.caret_paragraph(), caret);
    let band = shelf.area("map-band").unwrap();
    let end = shelf.area("map-End").unwrap();
    assert!(band.top() < end.top() && end.top() < band.bottom());

    let grabbed = band.center();
    let none = Modifiers::none();
    shelf
        .cx
        .simulate_mouse_down(grabbed, MouseButton::Left, none);
    assert_eq!(shelf.seen_from(), reached);
    let above = point(grabbed.x, px(1.0));
    shelf.cx.simulate_mouse_move(above, MouseButton::Left, none);
    assert_eq!(shelf.seen_from(), 0.0);
    shelf.cx.simulate_mouse_up(above, MouseButton::Left, none);
    shelf.cx.simulate_mouse_move(grabbed, None, none);
    assert_eq!(shelf.seen_from(), 0.0);
    finish(&mut shelf);
}

#[gpui::test]
fn the_minimap_is_used_from_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_long_chapter(&folder, cx);
    shelf.command("view.minimap.focus");
    shelf.strike("down down");
    let reached = shelf.seen_from();
    assert!(reached > 0.0);
    assert_eq!(shelf.caret_paragraph(), "Start");
    shelf.strike("pageup");
    assert!(shelf.seen_from() < reached);
    shelf.strike("enter");
    assert_eq!(shelf.caret_paragraph(), "End");
    shelf.cx.simulate_input("The ");
    assert!(shelf.has("map-The End"));
    shelf.command("view.minimap.focus");
    shelf.strike("home escape");
    assert_eq!(shelf.caret_paragraph(), "The End");
    finish(&mut shelf);
}
