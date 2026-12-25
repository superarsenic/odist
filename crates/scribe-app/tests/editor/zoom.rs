use crate::desk::Desk;
use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, point, px,
};
use scribe_app::editor::Zoom;
use scribe_core::{Node, Text};

const LEFT: MouseButton = MouseButton::Left;
const MIDDLE: MouseButton = MouseButton::Middle;

impl Desk {
    fn zoom(&mut self, zoom: f64) {
        self.cx.update(|window, cx| {
            cx.set_global(Zoom(zoom));
            self.view
                .update(cx, |view, cx| view.set_zoom(Zoom(zoom), window, cx));
        });
        self.cx.run_until_parked();
    }

    fn fit_width_or_go_back(&mut self) -> f64 {
        let zoom = self.cx.update(|window, cx| {
            let zoom = self
                .view
                .update(cx, |view, cx| view.fit_width_or_go_back(window, cx));
            cx.set_global(zoom);
            zoom.0
        });
        self.cx.run_until_parked();
        zoom
    }

    fn centre(&mut self) {
        self.cx.update(|window, cx| {
            self.view
                .update(cx, |view, cx| view.centre_pages(window, cx));
        });
        self.cx.run_until_parked();
    }

    fn pull(
        &mut self,
        button: MouseButton,
        modifiers: Modifiers,
        from: Point<Pixels>,
        by: Point<Pixels>,
    ) {
        self.cx.simulate_event(MouseDownEvent {
            position: from,
            modifiers,
            button,
            click_count: 1,
            first_mouse: false,
        });
        for to in [from + by / 2.0, from + by] {
            self.cx.simulate_mouse_move(to, button, modifiers);
        }
        self.cx.simulate_event(MouseUpEvent {
            position: from + by,
            modifiers,
            button,
            click_count: 1,
        });
    }

    fn wheel(&mut self, x: f32, y: f32, modifiers: Modifiers) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(400.0), px(300.0)),
            delta: ScrollDelta::Lines(point(x, y)),
            modifiers,
            ..ScrollEvent::default()
        });
    }

    fn corner(&mut self) -> Point<Pixels> {
        self.bounds(0..0).origin
    }
}

fn paragraphs(count: usize) -> Vec<Node> {
    let line = "The river ran past the mill and on to the harbour.";
    (0..count)
        .map(|_| Node::paragraph(Text::plain(line)))
        .collect()
}

fn is_near(left: Point<Pixels>, right: Point<Pixels>) -> bool {
    let apart = left - right;
    apart.x.abs() < px(1.0) && apart.y.abs() < px(1.0)
}

#[gpui::test]
fn zoom_scales_the_text_and_the_mouse_still_finds_it(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(3), cx);
    let height = desk.bounds(0..0).size.height;
    let advance = desk.after(9).x - desk.after(4).x;
    for zoom in [0.5, 1.5, 2.0] {
        desk.zoom(zoom);
        let scale = zoom as f32;
        let grown = desk.bounds(0..0).size.height;
        assert!((grown - height * scale).abs() < px(0.5), "{zoom}");
        let shown = desk.after(9).x - desk.after(4).x;
        assert!((shown - advance * scale).abs() < px(1.0), "{zoom}");
        let place = desk.after(9);
        desk.cx.simulate_click(place, Modifiers::none());
        assert_eq!(desk.caret(), (0, 9), "{zoom}");
        desk.put_caret(0, 0);
    }
}

#[gpui::test]
fn the_caret_stays_in_view_while_zooming(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(30), cx);
    desk.put_caret(12, 20);
    desk.zoom(3.0);
    let caret = desk.candidates();
    assert!(caret.top() >= px(0.0) && caret.bottom() <= px(600.0));
    assert!(caret.left() >= px(0.0) && caret.right() <= px(800.0));
}

#[gpui::test]
fn the_middle_button_and_ctrl_move_the_whole_view(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(100), cx);
    let caret = desk.caret();
    let start = point(px(400.0), px(300.0));
    for (button, modifiers) in [(MIDDLE, Modifiers::none()), (LEFT, Modifiers::control())] {
        desk.centre();
        let before = desk.corner();
        let by = point(px(150.0), px(90.0));
        desk.pull(button, modifiers, start, by);
        assert!(is_near(desk.corner(), before + by));
        assert_eq!((desk.anchor(), desk.caret()), (caret, caret));
        let back = point(px(-250.0), px(-400.0));
        desk.pull(button, modifiers, start, back);
        assert!(is_near(desk.corner(), before + by + back));
        desk.pull(button, modifiers, start, point(px(100.0), px(310.0)));
    }
}

#[gpui::test]
fn typing_brings_the_caret_back_and_centring_the_page(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(1), cx);
    let before = desk.corner();
    let start = point(px(400.0), px(300.0));
    desk.pull(
        MIDDLE,
        Modifiers::none(),
        start,
        point(px(-3000.0), px(-900.0)),
    );
    assert!(desk.candidates().right() < px(0.0));
    desk.write("s");
    let caret = desk.candidates();
    assert!(caret.left() > px(0.0) && caret.right() < px(800.0));
    assert!(caret.top() >= px(0.0) && caret.bottom() <= px(600.0));
    desk.centre();
    assert!((desk.corner().x - before.x).abs() < px(1.0));
}

#[gpui::test]
fn ctrl_and_a_click_without_moving_place_the_caret(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(1), cx);
    let (place, corner) = (desk.after(4), desk.corner());
    desk.pull(LEFT, Modifiers::control(), place, Point::default());
    assert_eq!((desk.anchor(), desk.caret()), ((0, 4), (0, 4)));
    assert_eq!(desk.corner(), corner);
}

#[gpui::test]
fn the_wheel_returns_a_moved_view_but_does_not_push_it_further(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(1), cx);
    let start = point(px(400.0), px(200.0));
    let before = desk.corner();
    desk.pull(MIDDLE, Modifiers::none(), start, point(px(0.0), px(200.0)));
    let moved = desk.corner();
    assert!((moved.y - before.y - px(200.0)).abs() < px(1.0));
    desk.wheel(0.0, 3.0, Modifiers::none());
    assert_eq!(desk.corner(), moved);
    desk.wheel(0.0, -3.0, Modifiers::none());
    assert!(desk.corner().y < moved.y);
    for _ in 0..10 {
        desk.wheel(0.0, -3.0, Modifiers::none());
    }
    assert!(desk.corner().y <= before.y);
}

#[gpui::test]
fn a_wide_page_scrolls_sideways_with_shift(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(1), cx);
    desk.zoom(2.0);
    let before = desk.corner().x;
    desk.wheel(0.0, -3.0, Modifiers::shift());
    assert!(desk.corner().x < before);
    for _ in 0..100 {
        desk.wheel(0.0, 3.0, Modifiers::shift());
    }
    let furthest = desk.corner().x;
    assert!(furthest > px(0.0));
    desk.wheel(3.0, 0.0, Modifiers::none());
    assert_eq!(desk.corner().x, furthest);
}

#[gpui::test]
fn fitting_to_the_width_again_goes_back_to_the_former_zoom_and_place(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(paragraphs(1), cx);
    desk.zoom(0.8);
    let start = point(px(400.0), px(300.0));
    desk.pull(MIDDLE, Modifiers::none(), start, point(px(60.0), px(0.0)));
    let left = desk.corner().x;
    let fitted = desk.fit_width_or_go_back();
    assert!((fitted - 0.8).abs() > 0.01);
    assert_eq!(desk.fit_width_or_go_back(), 0.8);
    assert!((desk.corner().x - left).abs() < px(1.0));
    desk.fit_width_or_go_back();
    desk.zoom(1.5);
    desk.zoom(fitted);
    assert_eq!(desk.fit_width_or_go_back(), fitted);
}

#[gpui::test]
fn text_without_pages_is_zoomed_as_well(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(paragraphs(1), cx);
    let height = desk.bounds(0..0).size.height;
    desk.zoom(2.0);
    assert!((desk.bounds(0..0).size.height - height * 2.0).abs() < px(0.5));
    let place = desk.after(9);
    desk.cx.simulate_click(place, Modifiers::none());
    assert_eq!(desk.caret(), (0, 9));
}
