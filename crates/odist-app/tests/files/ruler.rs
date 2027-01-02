use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, MouseButton, Pixels, TestAppContext, point, px, size};
use odist_app::editor::Page;
use odist_core::{PageSetup, attribute};
use odist_workspace::Switch;
use serde_json::json;

const MARKS: [&str; 5] = [
    "ruler-start",
    "ruler-end",
    "ruler-first-line",
    "ruler-left-margin",
    "ruler-right-margin",
];

pub fn with_a_ruler(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(800.0)));
    shelf.cx.run_until_parked();
    shelf
}

impl Shelf {
    fn margins(&mut self) -> [f64; 2] {
        self.cx.read(|cx| {
            let PageSetup { margins, .. } = self.project.read(cx).page_setup();
            [margins.left, margins.right]
        })
    }

    pub fn caret_x(&mut self) -> Pixels {
        self.cx.run_until_parked();
        self.view(|view, _, cx| {
            let caret = view.step(cx, |page| {
                let caret = page.selection().caret;
                page.layout_mut().caret_rectangle(caret).unwrap()
            });
            view.in_window(caret).left()
        })
    }

    pub fn pull(&mut self, mark: &'static str, by: f32) {
        let from = self.area(mark).unwrap().center();
        self.drag(from, point(px(by), px(0.0)));
    }

    pub fn middle(&mut self, mark: &'static str) -> Pixels {
        self.area(mark).unwrap().center().x
    }
}

#[gpui::test]
fn the_ruler_stands_above_the_text_and_shows_its_edges(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    for mark in MARKS {
        assert!(shelf.has(mark), "{mark}");
    }
    let caret = shelf.caret_x();
    assert!((shelf.middle("ruler-start") - caret).abs() < px(1.0));
    assert!((shelf.middle("ruler-first-line") - caret).abs() < px(1.0));
    let text = shelf.area("ruler-text").unwrap();
    assert!((text.left() - caret).abs() < px(1.0));
    assert!((text.right() - shelf.middle("ruler-end")).abs() < px(1.0));
    shelf.strike("ctrl-alt-l");
    assert!(shelf.has("ruler-start") && !shelf.has("ruler-left-margin"));
    let caret = shelf.caret_x();
    assert!((shelf.middle("ruler-start") - caret).abs() < px(1.0));
    finish(&mut shelf);
}

#[gpui::test]
fn a_pulled_mark_indents_the_paragraph_in_one_step(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    let before = shelf.caret_x();
    shelf.pull("ruler-start", 48.0);
    assert_eq!(shelf.own(attribute::INDENT_START), Some(json!(36)));
    assert!((shelf.caret_x() - before - px(48.0)).abs() < px(1.0));
    shelf.pull("ruler-first-line", -24.0);
    assert_eq!(shelf.own(attribute::FIRST_LINE_INDENT), Some(json!(-18)));
    assert_eq!(shelf.own(attribute::INDENT_START), Some(json!(36)));
    shelf.pull("ruler-end", -32.0);
    assert_eq!(shelf.own(attribute::INDENT_END), Some(json!(24)));
    assert!(!shelf.has("ruler-value"));
    shelf.strike("ctrl-z ctrl-z");
    assert_eq!(shelf.own(attribute::INDENT_END), None);
    assert_eq!(shelf.own(attribute::FIRST_LINE_INDENT), None);
    assert_eq!(shelf.own(attribute::INDENT_START), Some(json!(36)));
    shelf.strike("ctrl-z");
    assert!(!shelf.on_page(Page::has_own_paragraph_values));
    assert!((shelf.caret_x() - before).abs() < px(1.0));
    finish(&mut shelf);
}

#[gpui::test]
fn a_mark_shows_its_value_while_it_is_pulled_and_escape_lets_it_go(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    let before = shelf.caret_x();
    let from = shelf.area("ruler-start").unwrap().center();
    let none = Modifiers::none();
    shelf.cx.simulate_mouse_down(from, MouseButton::Left, none);
    shelf.cx.run_until_parked();
    assert!(!shelf.has("ruler-value"));
    let place = from + point(px(40.0), px(200.0));
    shelf.cx.simulate_mouse_move(place, MouseButton::Left, none);
    assert!(shelf.has("ruler-value"));
    assert!((shelf.caret_x() - before - px(40.0)).abs() < px(1.0));
    shelf.strike("escape");
    assert!(!shelf.has("ruler-value"));
    assert!((shelf.caret_x() - before).abs() < px(1.0));
    shelf.cx.simulate_mouse_up(place, MouseButton::Left, none);
    assert!(!shelf.on_page(Page::has_own_paragraph_values));
    shelf.cx.simulate_click(from, none);
    assert!(!shelf.on_page(Page::has_own_paragraph_values));
    shelf.strike("x");
    assert_eq!(shelf.written(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn a_pulled_margin_changes_all_pages(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    assert_eq!(shelf.margins(), [25.4, 25.4]);
    let edge = shelf.area("ruler-left-margin").unwrap();
    let grip = point(edge.left() + px(3.0), edge.center().y);
    shelf.drag(grip, point(px(40.0), px(0.0)));
    assert_eq!(shelf.margins(), [36.0, 25.4]);
    let edge = shelf.area("ruler-right-margin").unwrap();
    let grip = point(edge.right() - px(3.0), edge.center().y);
    shelf.drag(grip, point(px(40.0), px(0.0)));
    assert_eq!(shelf.margins(), [36.0, 15.0]);
    assert!(!shelf.on_page(Page::has_own_paragraph_values));
    finish(&mut shelf);
}

#[gpui::test]
fn the_ruler_is_turned_off_and_gives_its_room_to_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    let ruler = shelf.area("ruler").unwrap();
    let text = shelf.area("scroll-bar").unwrap();
    assert!(text.top() >= ruler.bottom());
    shelf.choose_in_submenu("menu-View", "option-view.ruler.toggle");
    assert!(!shelf.is_turned_on(Switch::Ruler) && !shelf.has("ruler"));
    let higher = shelf.area("scroll-bar").unwrap();
    assert_eq!(text.top() - higher.top(), ruler.size.height);
    shelf.command("view.ruler.toggle");
    assert!(shelf.has("ruler"));
    shelf.strike("f11");
    assert!(!shelf.has("ruler"));
    shelf.strike("f11");
    assert!(shelf.has("ruler"));
    finish(&mut shelf);
}
