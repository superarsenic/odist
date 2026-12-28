use super::EditorView;
use super::selecting::{MouseSelection, Unit, holds};
use super::view::ZoomStep;
use gpui::{
    App, Context, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, ScrollEvent, Task, Window, px,
};
use odist_core::{Position, Selection};
use odist_scene::Point;
use std::time::Duration;

const WHEEL_LINE: Pixels = px(24.0);
const SCROLLING_EDGE: f32 = 4.0;
const SCROLLING_PAUSE: Duration = Duration::from_millis(16);
const SCROLLED_SHARE: f32 = 0.2;
const FASTEST_SCROLLING: f32 = 80.0;
const DRAG_STARTS_AFTER: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuWanted(pub gpui::Point<Pixels>);

pub struct Drag {
    selection: MouseSelection,
    pointer: gpui::Point<Pixels>,
    scrolling: Option<Task<()>>,
}

pub struct Grip {
    pressed: gpui::Point<Pixels>,
    last: gpui::Point<Pixels>,
    button: MouseButton,
    is_moving: bool,
}

impl Grip {
    fn of_press(event: &MouseDownEvent, cx: &App) -> Option<Self> {
        let is_middle = event.button == MouseButton::Middle;
        (is_middle || event.modifiers.secondary(cx)).then_some(Self {
            pressed: event.position,
            last: event.position,
            button: event.button,
            is_moving: is_middle,
        })
    }

    pub fn is_moving(&self) -> bool {
        self.is_moving
    }
}

impl EditorView {
    pub fn is_selecting(&self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_empty_remark(cx);
        window.focus(&self.focus, cx);
        self.control_is_not_alone();
        self.point_at(None, cx);
        if self.grip.is_some() {
            return;
        }
        if let Some(grip) = Grip::of_press(event, cx) {
            self.drag = None;
            self.grip = Some(grip);
            cx.notify();
            return;
        }
        if self.leave_accepted_view(cx)
            || self.grab_image(event, window, cx)
            || self.grab_border(event, window, cx)
            || self.tick_task(event, window, cx)
            || self.press_note_number(event, window, cx)
            || self.press_label(event, window, cx)
        {
            return;
        }
        self.select_from(event, window, cx);
    }

    fn tick_task(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.on_page(event.position);
        let task = self.page.layout_mut().task_at(place);
        let Some(task) = task.filter(|_| event.button == MouseButton::Left) else {
            return false;
        };
        self.accept_composition(window, cx);
        self.change(window, cx, |page| page.tick(task));
        true
    }

    pub(super) fn press_for_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        if self.leave_accepted_view(cx) {
            return;
        }
        self.control_is_not_alone();
        self.point_at(None, cx);
        self.accept_composition(window, cx);
        let place = self.on_page(event.position);
        if let Some(hit) = self.page.layout_mut().hit_test(place)
            && !holds(&self.page, hit)
        {
            let chosen = self.picture_in_text_at(place);
            self.change(window, cx, |page| {
                page.select_without_scrolling(chosen.unwrap_or(Selection::at(hit)));
                Ok(())
            });
        }
        cx.emit(MenuWanted(event.position));
    }

    pub(super) fn press_menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let is_wanted = match key {
            "menu" => !modifiers.modified(),
            "f10" => modifiers == Modifiers::shift(),
            _ => false,
        };
        if !is_wanted {
            return;
        }
        cx.stop_propagation();
        self.accept_composition(window, cx);
        if let Some(caret) = self.shown_caret() {
            let below = self.in_window(caret).bottom_left();
            cx.emit(MenuWanted(below));
        }
    }

    fn picture_in_text_at(&mut self, place: Point) -> Option<Selection> {
        let start = self.page.layout_mut().picture_at(place)?;
        let node = self.page.document().node(start.node)?;
        node.picture_in_text(start.offset)?;
        Some(Selection {
            anchor: start,
            caret: Position::new(start.node, start.offset.0 + 1),
        })
    }

    fn select_from(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_composition(window, cx);
        let place = self.on_page(event.position);
        let chosen = self.picture_in_text_at(place);
        if let Some(chosen) = chosen.filter(|_| !event.modifiers.shift) {
            self.drag = None;
            self.change(window, cx, |page| {
                page.select(chosen);
                Ok(())
            });
            return;
        }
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
        if self.grip.is_some() {
            self.pull(event, window, cx);
            return;
        }
        if self.image_pull.is_some() {
            self.pull_image(event, cx);
            return;
        }
        if self.border_pull.is_some() {
            self.pull_border(event, cx);
            return;
        }
        if self.page.shows_accepted() {
            return;
        }
        let Some(drag) = &mut self.drag else {
            self.see_border_below(event, cx);
            self.see_handle_below(event, cx);
            self.see_target_below(event, cx);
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

    fn pull(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(grip) = &mut self.grip else {
            return;
        };
        cx.notify();
        if event.pressed_button != Some(grip.button) {
            self.grip = None;
            return;
        }
        let from_start = (event.position - grip.pressed).magnitude();
        grip.is_moving |= from_start >= DRAG_STARTS_AFTER;
        if !grip.is_moving {
            return;
        }
        let distance = event.position - std::mem::replace(&mut grip.last, event.position);
        let paper = self.page.paper().cloned();
        self.sight.drag(
            distance.x.into(),
            distance.y.into(),
            self.page.layout_mut(),
            paper.as_ref(),
        );
        window.invalidate_character_coordinates();
    }

    pub(super) fn release(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Left {
            self.let_go_of_border(window, cx);
            self.let_go_of_image(window, cx);
        }
        if event.button == MouseButton::Left && self.drag.take().is_some() {
            cx.notify();
        }
        let Some(grip) = self.grip.take_if(|grip| grip.button == event.button) else {
            return;
        };
        cx.notify();
        if !grip.is_moving && !self.follow_target_at(grip.pressed, window, cx) {
            let click = MouseDownEvent {
                position: grip.pressed,
                button: grip.button,
                click_count: 1,
                ..MouseDownEvent::default()
            };
            self.select_from(&click, window, cx);
            self.drag = None;
        }
    }

    pub(super) fn scroll(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let turned = event.delta.pixel_delta(WHEEL_LINE);
        let (mut x, mut y) = (-f32::from(turned.x), -f32::from(turned.y));
        if event.modifiers.secondary(cx) {
            self.turn_wheel_to_zoom(-y, cx);
            return;
        }
        if event.modifiers.shift && x == 0.0 {
            (x, y) = (y, 0.0);
        }
        self.point_at(None, cx);
        self.scroll_window_by(x, y);
        window.invalidate_character_coordinates();
        if self.drag.is_some() {
            self.select_to_pointer(window, cx);
        }
        cx.notify();
    }

    fn turn_wheel_to_zoom(&mut self, turned: f32, cx: &mut Context<Self>) {
        if self.wheel_towards_zoom * turned < 0.0 {
            self.wheel_towards_zoom = 0.0;
        }
        self.wheel_towards_zoom += turned;
        if self.wheel_towards_zoom.abs() < f32::from(WHEEL_LINE) {
            return;
        }
        let step = if self.wheel_towards_zoom > 0.0 {
            ZoomStep::In
        } else {
            ZoomStep::Out
        };
        self.wheel_towards_zoom = 0.0;
        cx.emit(step);
    }

    fn scroll_window_by(&mut self, x: f32, y: f32) {
        let paper = self.page.paper().cloned();
        self.sight
            .scroll(x, y, self.page.layout_mut(), paper.as_ref());
    }

    fn scroll_while_dragging(window: &Window, cx: &Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor().timer(SCROLLING_PAUSE).await;
                let scrolled = view.update_in(cx, |view, window, cx| {
                    let distance = view.scrolled_by_drag();
                    view.scroll_window_by(0.0, distance);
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
        let y = self.below_top(drag.pointer);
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
            y: place
                .y
                .clamp(0.0, (self.sight.layout_height() - 1.0).max(0.0)),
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
