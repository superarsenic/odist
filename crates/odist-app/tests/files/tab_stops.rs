use crate::menus::finish;
use crate::ruler::with_a_ruler;
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, point, px, size};
use odist_core::{StyleRef, attribute};
use serde_json::{Value, json};

impl Shelf {
    fn stops(&mut self) -> Option<Value> {
        self.own(attribute::TAB_STOPS)
    }

    fn click_ruler_at(&mut self, points: f32) {
        let start = self.area("ruler-room").unwrap();
        let place = point(start.left() + px(points / 0.75), start.center().y);
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn double_click(&mut self, mark: &'static str) {
        let position = self.area(mark).unwrap().center();
        for click_count in [1, 2] {
            self.cx.simulate_event(MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count,
                ..MouseDownEvent::default()
            });
            self.cx.simulate_event(MouseUpEvent {
                position,
                button: MouseButton::Left,
                click_count,
                ..MouseUpEvent::default()
            });
        }
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn the_tab_key_writes_a_tab_that_reaches_the_next_stop(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    let start = shelf.caret_x();
    shelf.strike("tab");
    assert_eq!(shelf.written(), "\ttext");
    assert!((shelf.caret_x() - start - px(48.0)).abs() < px(0.5));
    shelf.click_ruler_at(100.0);
    assert!((shelf.caret_x() - start - px(100.0 / 0.75)).abs() < px(1.0));
    shelf.strike("ctrl-z ctrl-z");
    assert_eq!(shelf.written(), "text");
    shelf.command("editor.tab");
    assert_eq!(shelf.written(), "\ttext");
    shelf.strike("backspace");
    assert_eq!(shelf.written(), "text");
    finish(&mut shelf);
}

#[gpui::test]
fn tab_moves_several_paragraphs_in_and_keeps_their_words(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    shelf.strike("end enter o n e ctrl-a tab");
    assert_eq!(shelf.written(), "text\none");
    assert_eq!(shelf.own(attribute::INDENT_START), Some(json!(36)));
    finish(&mut shelf);
}

#[gpui::test]
fn a_stop_is_set_moved_turned_and_taken_off_on_the_ruler(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    shelf.click_ruler_at(72.0);
    assert_eq!(shelf.stops(), Some(json!([{"at": 72}])));
    shelf.pull("ruler-stop-72", 48.0);
    assert_eq!(shelf.stops(), Some(json!([{"at": 108}])));
    shelf.click_ruler_at(200.0);
    shelf.double_click("ruler-stop-108");
    let centred = json!([{"at": 108, "kind": "center"}, {"at": 200}]);
    assert_eq!(shelf.stops(), Some(centred.clone()));
    let from = shelf.area("ruler-stop-108").unwrap().center();
    shelf.drag(from, point(px(10.0), px(200.0)));
    assert_eq!(shelf.stops(), Some(json!([{"at": 200}])));
    assert!(!shelf.has("ruler-stop-108"));
    shelf.strike("ctrl-z");
    assert_eq!(shelf.stops(), Some(centred));
    finish(&mut shelf);
}

#[gpui::test]
fn escape_leaves_the_stops_as_they_were(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    let room = shelf.area("ruler-room").unwrap();
    let place = point(room.left() + px(160.0), room.center().y);
    let none = Modifiers::none();
    shelf.cx.simulate_mouse_down(place, MouseButton::Left, none);
    shelf.cx.run_until_parked();
    assert!(shelf.has("ruler-stop-120") && shelf.has("ruler-value"));
    shelf.strike("escape");
    shelf.cx.simulate_mouse_up(place, MouseButton::Left, none);
    shelf.cx.run_until_parked();
    assert!(!shelf.has("ruler-stop-120"));
    assert_eq!(shelf.stops(), None);
    finish(&mut shelf);
}

#[gpui::test]
fn stops_are_set_in_the_panel_by_keyboard_alone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(2200.0)));
    shelf.select_text(0, 4);
    shelf.strike("shift-f9");
    shelf.point_and_click("add-tab-stop");
    assert_eq!(shelf.stops(), Some(json!([{"at": 36}])));
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("150");
    shelf.strike("enter");
    assert_eq!(shelf.stops(), Some(json!([{"at": 150}])));
    shelf.strike("tab enter down down enter");
    assert_eq!(shelf.stops(), Some(json!([{"at": 150, "kind": "end"}])));
    shelf.strike("tab");
    shelf.press("enter");
    assert_eq!(shelf.stops(), None);
    shelf.press("enter");
    assert_eq!(shelf.stops(), Some(json!([{"at": 36}])));
    finish(&mut shelf);
}

#[gpui::test]
fn a_style_has_stops_of_its_own(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_ruler(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(2200.0)));
    shelf.select_text(0, 4);
    shelf.strike("shift-f9");
    shelf.point_and_click("style-add-tab-stop");
    shelf.enter_number("style-field-Tab stop 1", "90");
    let look = shelf.look_of(StyleRef::Body);
    assert_eq!(look.tab_stops.to_value(), json!([{"at": 90}]));
    assert_eq!(shelf.stops(), None);
    assert!(shelf.has("ruler-stop-90") && shelf.has("style-changed-Tab stops"));
    finish(&mut shelf);
}
