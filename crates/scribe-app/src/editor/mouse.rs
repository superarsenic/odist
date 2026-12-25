use super::EditorView;
use super::selecting::{MouseSelection, Unit};
use gpui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollEvent, Task,
    Window, px,
};
use scribe_scene::Point;
use std::time::Duration;

const WHEEL_LINE: Pixels = px(24.0);
const SCROLLING_EDGE: f32 = 4.0;
const SCROLLING_PAUSE: Duration = Duration::from_millis(16);
const SCROLLED_SHARE: f32 = 0.2;
const FASTEST_SCROLLING: f32 = 80.0;

pub struct Drag {
    selection: MouseSelection,
    pointer: gpui::Point<Pixels>,
    scrolling: Option<Task<()>>,
}

impl EditorView {
    pub(super) fn press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.accept_composition(window, cx);
        let place = self.on_page(event.position);
        let Some(hit) = self.page.layout_mut().hit_test(place) else {
            return;
        };
        let unit = Unit::of_clicks(event.click_count);
        let selection = if event.modifiers.shift {
            MouseSelection::extending(&self.page, unit)
        } else {
            MouseSelection::start(&mut self.page, hit, unit)
        };
        self.drag = Some(Drag {
            selection,
            pointer: event.position,
            scrolling: None,
        });
        self.change(window, cx, |page| {
            let reached = selection.reaching(page, hit);
            page.select(reached);
            Ok(())
        });
    }

    pub(super) fn move_mouse(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        drag.pointer = event.position;
        let is_scrolling = drag.scrolling.is_some();
        self.select_to_pointer(window, cx);
        let should_scroll = self.scrolled_by_drag() != 0.0;
        if should_scroll == is_scrolling {
            return;
        }
        let scrolling = should_scroll.then(|| Self::scroll_while_dragging(window, cx));
        if let Some(drag) = &mut self.drag {
            drag.scrolling = scrolling;
        }
    }

    pub(super) fn release(&mut self, event: &MouseUpEvent) {
        if event.button == MouseButton::Left {
            self.drag = None;
        }
    }

    pub(super) fn scroll(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let distance = -f64::from(f32::from(event.delta.pixel_delta(WHEEL_LINE).y));
        self.page.layout_mut().scroll_by(distance);
        window.invalidate_character_coordinates();
        if self.drag.is_some() {
            self.select_to_pointer(window, cx);
        }
        cx.notify();
    }

    fn scroll_while_dragging(window: &Window, cx: &Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor().timer(SCROLLING_PAUSE).await;
                let scrolled = view.update_in(cx, |view, window, cx| {
                    let distance = view.scrolled_by_drag();
                    view.page.layout_mut().scroll_by(f64::from(distance));
                    view.select_to_pointer(window, cx);
                });
                if scrolled.is_err() {
                    return;
                }
            }
        })
    }

    fn scrolled_by_drag(&self) -> f32 {
        let Some(drag) = &self.drag else {
            return 0.0;
        };
        let y = self.on_page(drag.pointer).y;
        let above = (SCROLLING_EDGE - y).max(0.0);
        let below = (y - (self.view_height() - SCROLLING_EDGE)).max(0.0);
        let speed = |beyond: f32| (beyond * SCROLLED_SHARE).ceil().min(FASTEST_SCROLLING);
        speed(below) - speed(above)
    }

    fn select_to_pointer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        let (selection, pointer) = (drag.selection, drag.pointer);
        let place = self.on_page(pointer);
        let in_view = Point {
            y: place.y.clamp(0.0, (self.view_height() - 1.0).max(0.0)),
            ..place
        };
        if let Some(hit) = self.page.layout_mut().hit_test(in_view) {
            self.change(window, cx, |page| {
                let reached = selection.reaching(page, hit);
                page.select_without_scrolling(reached);
                Ok(())
            });
        }
    }
}
