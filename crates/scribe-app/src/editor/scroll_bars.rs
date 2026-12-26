use super::view::EditorView;
use crate::theme::Theme;
use gpui::{
    AnyElement, App, Context, CursorStyle, DispatchPhase, Entity, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Styled, Window,
    canvas, div, prelude::FluentBuilder, px, size,
};

const STRIP: f32 = 12.0;
const EDGE: f32 = 2.0;
const CLEAR_OF_A_PANEL: f32 = 6.0;
const THIN: f32 = 5.0;
const THICK: f32 = 8.0;
const SHORTEST: f32 = 32.0;
const AT_REST: f32 = 0.45;
const BELOW_THE_MOUSE: f32 = 0.65;
const PULLED: f32 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Down,
    Sideways,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ScrollPull {
    way: Way,
    grabbed_at: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    start: f32,
    room: f32,
    length: f32,
    furthest: f64,
    reached: f64,
}

impl Bar {
    fn of(start: f32, end: f32, seen: f64, reached: f64, furthest: f64) -> Option<Self> {
        let room = end - start;
        if furthest < 0.5 || room <= SHORTEST {
            return None;
        }
        let share = (seen / (seen + furthest)) as f32;
        Some(Self {
            start,
            room,
            length: (room * share).clamp(SHORTEST, room),
            furthest,
            reached: reached.clamp(0.0, furthest),
        })
    }

    fn thumb(&self) -> f32 {
        let share = (self.reached / self.furthest) as f32;
        self.start + share * (self.room - self.length)
    }

    fn reached_with_thumb_at(&self, place: f32) -> f64 {
        let free = (self.room - self.length).max(1.0);
        let share = ((place - self.start) / free).clamp(0.0, 1.0);
        f64::from(share) * self.furthest
    }

    fn grab(&self, place: f32) -> f32 {
        let inside = place - self.thumb();
        if (0.0..=self.length).contains(&inside) {
            inside
        } else {
            self.length / 2.0
        }
    }
}

fn beside(covered: f32) -> f32 {
    if covered > 0.0 {
        covered + CLEAR_OF_A_PANEL
    } else {
        EDGE
    }
}

pub(super) fn scroll_bars(view: Entity<EditorView>) -> impl IntoElement + Styled {
    let pulled = view.clone();
    canvas(
        move |bounds, window, cx| {
            let bars = view.update(cx, |view, cx| view.bars(cx));
            let mut layer = div()
                .relative()
                .w(bounds.size.width)
                .h(bounds.size.height)
                .children(bars)
                .into_any_element();
            let room = size(bounds.size.width.into(), bounds.size.height.into());
            layer.prepaint_as_root(bounds.origin, room, window, cx);
            layer
        },
        move |_, mut layer: AnyElement, window, cx| {
            layer.paint(window, cx);
            follow_pull(&pulled, window, cx);
        },
    )
    .absolute()
    .size_full()
}

fn follow_pull(view: &Entity<EditorView>, window: &mut Window, cx: &App) {
    if view.read(cx).scroll_pull.is_none() {
        return;
    }
    let moved = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            cx.stop_propagation();
            moved.update(cx, |view, cx| view.pull_bar(event, window, cx));
        }
    });
    let released = view.clone();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            released.update(cx, |view, cx| {
                view.scroll_pull = None;
                cx.notify();
            });
        }
    });
}

impl EditorView {
    fn bar(&self, way: Way) -> Option<Bar> {
        let covered = self.sight.covered();
        let paper = self.page.paper();
        match way {
            Way::Down => {
                let layout = self.page.layout();
                let seen = layout.view_height();
                let furthest = layout.content_height() - seen;
                let end = self.view_height() - EDGE;
                Bar::of(
                    self.covered_above() + EDGE,
                    end,
                    seen,
                    layout.top(),
                    furthest,
                )
            }
            Way::Sideways => {
                let (side, furthest) = self.sight.sideways(paper);
                let width = self.sight.width();
                let seen = width - covered.left - covered.right;
                let end = width - beside(covered.right) - STRIP;
                Bar::of(
                    beside(covered.left),
                    end,
                    seen.max(1.0).into(),
                    side.into(),
                    furthest.into(),
                )
            }
        }
    }

    fn bars(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut bars = Vec::new();
        for way in [Way::Down, Way::Sideways] {
            if let Some(bar) = self.bar(way) {
                bars.push(self.drawn_bar(way, bar, cx));
            }
        }
        bars
    }

    fn drawn_bar(&self, way: Way, bar: Bar, cx: &mut Context<Self>) -> AnyElement {
        let muted = Theme::of(cx).muted;
        let is_pulled = self.scroll_pull.is_some_and(|pull| pull.way == way);
        let (name, thumb_name) = match way {
            Way::Down => ("scroll-bar", "scroll-thumb"),
            Way::Sideways => ("side-scroll-bar", "side-scroll-thumb"),
        };
        let thickness = if is_pulled { THICK } else { THIN };
        let strength = if is_pulled { PULLED } else { AT_REST };
        let from_start = px(bar.thumb() - bar.start);
        let thumb = div()
            .debug_selector(move || thumb_name.into())
            .absolute()
            .rounded_full()
            .bg(muted.opacity(strength));
        let thumb = match way {
            Way::Down => thumb
                .right_0()
                .top(from_start)
                .w(px(thickness))
                .h(px(bar.length)),
            Way::Sideways => thumb
                .bottom_0()
                .left(from_start)
                .h(px(thickness))
                .w(px(bar.length)),
        };
        let thumb = thumb.when(!is_pulled, |thumb| {
            thumb.group_hover(name, move |style| {
                let style = style.bg(muted.opacity(BELOW_THE_MOUSE));
                match way {
                    Way::Down => style.w(px(THICK)),
                    Way::Sideways => style.h(px(THICK)),
                }
            })
        });
        let strip = div()
            .id(name)
            .debug_selector(move || name.into())
            .group(name)
            .block_mouse_except_scroll()
            .cursor(CursorStyle::Arrow)
            .absolute()
            .child(thumb)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event, window, cx| view.press_bar(way, event, window, cx)),
            );
        let strip = match way {
            Way::Down => strip
                .right(px(beside(self.sight.covered().right)))
                .top(px(bar.start))
                .w(px(STRIP))
                .h(px(bar.room)),
            Way::Sideways => strip
                .bottom(px(EDGE))
                .left(px(bar.start))
                .h(px(STRIP))
                .w(px(bar.room)),
        };
        strip.into_any_element()
    }

    fn press_bar(
        &mut self,
        way: Way,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        let place = self.along(way, event.position);
        let Some(bar) = self.bar(way) else {
            return;
        };
        let grabbed_at = bar.grab(place);
        self.scroll_pull = Some(ScrollPull { way, grabbed_at });
        self.move_bar(way, place - grabbed_at, window, cx);
    }

    fn pull_bar(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.scroll_pull else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.scroll_pull = None;
            cx.notify();
            return;
        }
        let place = self.along(pull.way, event.position);
        self.move_bar(pull.way, place - pull.grabbed_at, window, cx);
    }

    fn move_bar(&mut self, way: Way, thumb: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bar) = self.bar(way) else {
            return;
        };
        let reached = bar.reached_with_thumb_at(thumb);
        match way {
            Way::Down => self.scroll_to(reached, cx),
            Way::Sideways => {
                let paper = self.page.paper().copied();
                self.sight.put_side(Some(reached as f32), paper.as_ref());
            }
        }
        window.invalidate_character_coordinates();
        cx.notify();
    }

    fn along(&self, way: Way, place: gpui::Point<gpui::Pixels>) -> f32 {
        let inside = place - self.area().origin;
        match way {
            Way::Down => inside.y.into(),
            Way::Sideways => inside.x.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_shows_which_part_of_the_document_is_seen() {
        let bar = |reached| Bar::of(2.0, 402.0, 500.0, reached, 1_500.0).unwrap();
        assert_eq!(bar(0.0).length, 100.0);
        assert_eq!(bar(0.0).thumb(), 2.0);
        assert_eq!(bar(750.0).thumb(), 152.0);
        assert_eq!(bar(1_500.0).thumb() + 100.0, 402.0);
        assert_eq!(bar(9_000.0), bar(1_500.0));
        assert_eq!(Bar::of(2.0, 402.0, 500.0, 0.0, 0.0), None);
        assert_eq!(Bar::of(2.0, 20.0, 500.0, 0.0, 900.0), None);
    }

    #[test]
    fn pulling_the_thumb_reaches_every_place_even_in_a_long_document() {
        let bar = Bar::of(0.0, 400.0, 500.0, 0.0, 1_000_000.0).unwrap();
        assert_eq!(bar.length, SHORTEST);
        assert_eq!(bar.reached_with_thumb_at(-50.0), 0.0);
        assert_eq!(bar.reached_with_thumb_at(184.0), 500_000.0);
        assert_eq!(bar.reached_with_thumb_at(900.0), 1_000_000.0);
        assert_eq!(bar.grab(10.0), 10.0);
        assert_eq!(bar.grab(300.0), SHORTEST / 2.0);
    }
}
