use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, point, px};
use odist_app::editor::{Aids, Zoom};
use odist_app::files::Project;

impl Shelf {
    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn zoom(&mut self) -> f64 {
        self.cx.read(|cx| {
            let settings = self.project.read(cx).settings();
            assert!((settings.unwrap().zoom() - Zoom::of(cx).0).abs() < 0.001);
            Zoom::of(cx).0
        })
    }

    fn press_button(&mut self, name: &'static str) {
        let place = self.cx.debug_bounds(name).unwrap().center();
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn turn_wheel(&mut self, delta: ScrollDelta) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(300.0), px(300.0)),
            delta,
            modifiers: Modifiers::control(),
            ..ScrollEvent::default()
        });
        self.cx.run_until_parked();
    }

    fn shows(&mut self, name: &'static str) -> bool {
        self.cx.debug_bounds(name).is_some()
    }
}

fn in_a_chapter(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf
}

fn finish(shelf: &mut Shelf) {
    shelf.act(Project::finish);
    shelf.wait_for("everything is closed", |shelf| shelf.is_finished());
}

#[gpui::test]
fn shortcuts_and_the_status_bar_zoom_and_the_zoom_is_remembered(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(shelf.shows("100%"));
    shelf.keys("ctrl-=");
    assert_eq!(shelf.zoom(), 1.1);
    shelf.press_button("view.zoomIn");
    assert_eq!(shelf.zoom(), 1.25);
    assert!(shelf.shows("125%"));
    shelf.keys("ctrl-- ctrl-- ctrl--");
    assert_eq!(shelf.zoom(), 0.9);
    shelf.press_button("view.zoomReset");
    assert_eq!(shelf.zoom(), 1.0);
    shelf.press_button("view.zoomOut");
    finish(&mut shelf);
    cx.update(|cx| cx.set_global(Zoom::default()));
    let mut again = in_a_chapter(&folder, cx);
    assert_eq!(again.zoom(), 0.9);
    assert!(again.shows("90%"));
    finish(&mut again);
}

#[gpui::test]
fn the_wheel_with_ctrl_zooms_one_step_for_each_notch(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.turn_wheel(ScrollDelta::Lines(point(0.0, 3.0)));
    assert_eq!(shelf.zoom(), 1.1);
    shelf.turn_wheel(ScrollDelta::Lines(point(0.0, -3.0)));
    assert_eq!(shelf.zoom(), 1.0);
    for _ in 0..5 {
        shelf.turn_wheel(ScrollDelta::Pixels(point(px(0.0), px(5.0))));
    }
    assert_eq!(shelf.zoom(), 1.1);
    finish(&mut shelf);
}

#[gpui::test]
fn facing_pages_are_turned_on_and_off_in_the_bottom_bar(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = in_a_chapter(&folder, cx);
    for is_on in [true, false] {
        shelf.press_button("view.facingPages.toggle");
        let shown = shelf.cx.read(|cx| Aids::of(cx).shows_facing_pages);
        assert_eq!(shown, is_on);
    }
    finish(&mut shelf);
}

#[gpui::test]
fn zooming_to_the_page_width_is_offered_only_with_pages(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.press_button("view.zoomFitWidth");
    let fitted = shelf.zoom();
    assert!((fitted - 1.0).abs() > 0.001);
    shelf.keys("ctrl-alt-0");
    assert_eq!(shelf.zoom(), 1.0);
    shelf.keys("ctrl-alt-l");
    assert!(!shelf.shows("view.zoomFitWidth"));
    assert!(!shelf.shows("view.facingPages.toggle"));
    shelf.keys("ctrl-alt-0");
    assert_eq!(shelf.zoom(), 1.0);
    finish(&mut shelf);
}

#[gpui::test]
fn the_controls_of_pages_and_zoom_are_in_the_middle_and_cover_no_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.wait_for("the words are counted", |shelf| {
        shelf
            .cx
            .executor()
            .advance_clock(std::time::Duration::from_millis(50));
        shelf.shows("1 word")
    });
    let across = |shelf: &mut Shelf, name| shelf.cx.debug_bounds(name).unwrap();
    let width = shelf.cx.update(|window, _| window.viewport_size().width);
    let first = across(&mut shelf, "view.facingPages.toggle");
    let zoom_out = across(&mut shelf, "view.zoomOut");
    let zoom_in = across(&mut shelf, "view.zoomIn");
    let last = across(&mut shelf, "view.zoomFitWidth");
    let before = zoom_out.left() - first.right();
    let after = last.left() - zoom_in.right();
    assert!(before >= px(20.0));
    assert!((before - after).abs() <= px(1.0), "{before} and {after}");
    let percentage = across(&mut shelf, "view.zoomReset").center().x;
    assert!((percentage - width / 2.0).abs() <= px(1.0));
    assert!(across(&mut shelf, "Page 1 of 1").right() <= first.left());
    assert!(last.right() <= across(&mut shelf, "1 word").left());
    assert!(across(&mut shelf, "1 word").right() <= across(&mut shelf, "Saved").left());
    finish(&mut shelf);
}
