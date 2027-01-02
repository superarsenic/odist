use super::{EditorView, Notice};
use crate::theme::{Theme, on_screen, px, row_height, small_font_size};
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DispatchPhase, Entity, EventEmitter, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, PathBuilder, Pixels, StatefulInteractiveElement, Styled, Window, canvas, div,
    fill, point, size,
};
use gpui_component::tooltip::Tooltip;
use odist_core::edit::{self, ParagraphValue};
use odist_core::style::{TabKind, TabStop, TabStops};
use odist_core::{Document, ResolvedStyles, Selection, Transaction};
use odist_layout::{Indent, LAYOUT_UNITS_PER_INCH, Ruled};

const HEIGHT: f32 = 24.0;
const AROUND_BAND: f32 = 4.0;
const MARKER: f32 = 11.0;
const MARKER_GRIP: f32 = 16.0;
const MARGIN_GRIP: [f32; 2] = [16.0, 6.0];
const NUMBER_SIZE: f32 = 10.0;
const NUMBER_ROOM: f32 = 30.0;
const SHORT_TICK: f32 = 3.0;
const LONG_TICK: f32 = 6.0;
const ROOM_FOR_MILLIMETRES: f32 = 75.0;
const BELOW_RULER: f32 = 6.0;
const ROOM_FOR_VALUE: f32 = 150.0;
const MILLIMETRES_PER_INCH: f64 = 25.4;
const WIDEST_MARGIN: f64 = 100.0;
const NARROWEST_TEXT: f64 = 30.0;
const STOP: f32 = 7.0;
const STOP_LINE: f32 = 2.0;
const STOP_GRIP: f32 = 12.0;
const USUAL_STOP: f32 = 3.0;
const HEIGHTS_TO_TAKE_OFF: f32 = 2.5;
const STEPS: [(u16, u16); 4] = [(1, 2), (2, 2), (5, 5), (10, 2)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarginSide {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarginPulled {
    pub side: MarginSide,
    pub millimetres: f64,
}

impl EventEmitter<MarginPulled> for EditorView {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Indent(Indent),
    Margin(MarginSide),
    Stop(TabKind),
}

const MARGINS: [Mark; 2] = [
    Mark::Margin(MarginSide::Left),
    Mark::Margin(MarginSide::Right),
];
const INDENTS: [Mark; 3] = [
    Mark::Indent(Indent::End),
    Mark::Indent(Indent::Start),
    Mark::Indent(Indent::FirstLine),
];

impl Mark {
    const fn name(self) -> &'static str {
        match self {
            Self::Indent(Indent::Start) => "Indent before",
            Self::Indent(Indent::End) => "Indent after",
            Self::Indent(Indent::FirstLine) => "First line",
            Self::Margin(MarginSide::Left) => "Left margin",
            Self::Margin(MarginSide::Right) => "Right margin",
            Self::Stop(TabKind::Start) => "Left tab stop",
            Self::Stop(TabKind::Center) => "Centre tab stop",
            Self::Stop(TabKind::End) => "Right tab stop",
            Self::Stop(TabKind::Decimal) => "Decimal tab stop",
        }
    }

    const fn hint(self) -> &'static str {
        match self {
            Self::Margin(MarginSide::Left) => "Left margin of all pages",
            Self::Margin(MarginSide::Right) => "Right margin of all pages",
            Self::Indent(_) | Self::Stop(_) => self.name(),
        }
    }

    const fn selector(self) -> &'static str {
        match self {
            Self::Indent(Indent::Start) => "ruler-start",
            Self::Indent(Indent::End) => "ruler-end",
            Self::Indent(Indent::FirstLine) => "ruler-first-line",
            Self::Margin(MarginSide::Left) => "ruler-left-margin",
            Self::Margin(MarginSide::Right) => "ruler-right-margin",
            Self::Stop(_) => "ruler-stop",
        }
    }

    const fn unit(self) -> &'static str {
        match self {
            Self::Indent(_) | Self::Stop(_) => "pt",
            Self::Margin(_) => "mm",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Sheet {
    left: f32,
    width: f32,
    margins: Option<[f32; 2]>,
}

fn millimetres(units: f32) -> f64 {
    f64::from(units) / LAYOUT_UNITS_PER_INCH * MILLIMETRES_PER_INCH
}

fn units(millimetres: f64) -> f32 {
    (millimetres / MILLIMETRES_PER_INCH * LAYOUT_UNITS_PER_INCH) as f32
}

impl Sheet {
    fn place_of(self, side: MarginSide) -> Option<f32> {
        let [left, right] = self.margins?;
        Some(match side {
            MarginSide::Left => self.left + left,
            MarginSide::Right => self.left + self.width - right,
        })
    }

    fn millimetres_at(self, side: MarginSide, x: f32) -> Option<f64> {
        let [left, right] = self.margins?;
        let (wanted, other) = match side {
            MarginSide::Left => (x - self.left, right),
            MarginSide::Right => (self.left + self.width - x, left),
        };
        let room = millimetres(self.width - other) - NARROWEST_TEXT;
        let most = room.clamp(0.0, WIDEST_MARGIN);
        Some(millimetres(wanted).clamp(0.0, most).round())
    }

    fn with_margin(self, side: MarginSide, width: f64) -> Self {
        let margins = self.margins.map(|[left, right]| match side {
            MarginSide::Left => [units(width), right],
            MarginSide::Right => [left, units(width)],
        });
        Self { margins, ..self }
    }
}

pub(super) struct RulerPull {
    mark: Mark,
    from_mark: f32,
    pressed: Pixels,
    sheet: Sheet,
    ruled: Option<Ruled>,
    pulled_to: Option<f64>,
    former_stop: Option<f64>,
    is_off: bool,
}

impl RulerPull {
    fn stops_after(&self, stops: &TabStops) -> TabStops {
        let Mark::Stop(kind) = self.mark else {
            return stops.clone();
        };
        let others = self
            .former_stop
            .map_or_else(|| stops.clone(), |former| stops.without(former));
        match self.pulled_to.filter(|_| !self.is_off) {
            Some(at) => others.with(TabStop { at, kind }),
            None => others,
        }
    }

    fn value_at(&self, x: f32) -> Option<f64> {
        let x = x - self.from_mark;
        match self.mark {
            Mark::Indent(indent) => self.ruled?.points_at(indent, x),
            Mark::Margin(side) => self.sheet.millimetres_at(side, x),
            Mark::Stop(_) => self.ruled?.tab_at(x),
        }
    }
}

fn indented(
    document: &Document,
    selection: Selection,
    styles: &ResolvedStyles,
    (indent, points): (Indent, f64),
) -> Transaction {
    let value = match indent {
        Indent::Start => ParagraphValue::IndentStart(points),
        Indent::End => ParagraphValue::IndentEnd(points),
        Indent::FirstLine => ParagraphValue::FirstLineIndent(points),
    };
    edit::set_paragraph_value(document, selection, value, styles)
}

struct Tick {
    x: f32,
    number: Option<u16>,
    is_long: bool,
}

fn ticks(zero: f32, (start, end): (f32, f32), centimetre: f32, room: f32) -> Vec<Tick> {
    let fitting = STEPS
        .into_iter()
        .find(|(step, _)| f32::from(*step) * centimetre >= room);
    let (step, usual_parts) = fitting.unwrap_or(STEPS[STEPS.len() - 1]);
    let has_millimetres = step == 1 && centimetre >= room / NUMBER_ROOM * ROOM_FOR_MILLIMETRES;
    let parts = if has_millimetres { 10 } else { usual_parts };
    let distance = f32::from(step) * centimetre / f32::from(parts);
    let side = |reach: f32, towards: f32| {
        let count = (reach / distance).floor().max(0.0) as u16;
        (0..=count).map(move |index| Tick {
            x: zero + towards * f32::from(index) * distance,
            number: index.is_multiple_of(parts).then(|| index / parts * step),
            is_long: has_millimetres && index.is_multiple_of(parts / 2),
        })
    };
    let before = side(zero - start, -1.0).skip(1);
    let all = before.chain(side(end - zero, 1.0));
    all.filter(|tick| tick.x > start && tick.x < end).collect()
}

pub(super) fn height() -> f32 {
    on_screen(row_height(HEIGHT))
}

pub(super) fn ruler(view: Entity<EditorView>) -> impl IntoElement {
    let pulled = view.clone();
    canvas(
        move |bounds, window, cx| {
            let content = view.update(cx, |view, cx| view.drawn_ruler(bounds, cx));
            let mut layer = div()
                .debug_selector(|| "ruler".into())
                .relative()
                .w(bounds.size.width)
                .h(bounds.size.height)
                .children(content)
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
    .top_0()
    .left_0()
    .w_full()
    .h(gpui::px(height()))
}

fn follow_pull(view: &Entity<EditorView>, window: &mut Window, cx: &App) {
    if view.read(cx).ruler_pull.is_none() {
        return;
    }
    window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
    let moved = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            cx.stop_propagation();
            moved.update(cx, |view, cx| view.pull_on_ruler(event, cx));
        }
    });
    let released = view.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            released.update(cx, |view, cx| view.let_go_on_ruler(window, cx));
        }
    });
}

fn triangle(points_up: bool, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let (left, right) = (bounds.left(), bounds.right());
            let middle = bounds.center().x;
            let (base, tip) = if points_up {
                (bounds.bottom(), bounds.top())
            } else {
                (bounds.top(), bounds.bottom())
            };
            let mut path = PathBuilder::fill();
            path.move_to(point(left, base));
            path.line_to(point(right, base));
            path.line_to(point(middle, tip));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size_full()
}

impl EditorView {
    fn sheet_on_ruler(&self, ruled: Option<&Ruled>) -> Sheet {
        let page_left = ruled.map_or(0.0, |ruled| ruled.page_left);
        self.page.paper().map_or_else(
            || Sheet {
                left: 0.0,
                width: self.sight.column_width(),
                margins: None,
            },
            |paper| Sheet {
                left: page_left - paper.margin_left,
                width: paper.width,
                margins: Some([paper.margin_left, paper.margin_right]),
            },
        )
    }

    fn ruled(&mut self) -> Option<Ruled> {
        let caret = self.page.selection().caret;
        self.page.layout_mut().ruled(caret)
    }

    fn drawn_ruler(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ruled = self.ruled();
        let mut sheet = self.sheet_on_ruler(ruled.as_ref());
        let pulled = self.ruler_pull.as_ref();
        let pulled = pulled.and_then(|pull| Some((pull.mark, pull.pulled_to?)));
        if let Some((Mark::Margin(side), width)) = pulled {
            sheet = sheet.with_margin(side, width);
        }
        let theme = Theme::of(cx);
        let has_pages = self.page.paper().is_some();
        let (origin, scale) = (self.origin().x, self.sight.zoom().scale());
        let shown = |x: f32| (x + origin) * scale;
        let height = f32::from(bounds.size.height);
        let around = on_screen(AROUND_BAND);
        let band = |left: f32, right: f32, color: Hsla| {
            div()
                .absolute()
                .top(gpui::px(around))
                .h(gpui::px(height - 2.0 * around))
                .left(gpui::px(left))
                .w(gpui::px((right - left).max(0.0)))
                .bg(color)
        };
        let (start, end) = (shown(sheet.left), shown(sheet.left + sheet.width));
        let side = |side| sheet.place_of(side).map(shown);
        let text_start = side(MarginSide::Left).unwrap_or(start);
        let text_end = side(MarginSide::Right).unwrap_or(end);
        let zero = match pulled {
            Some((Mark::Margin(MarginSide::Left), _)) => text_start,
            _ => shown(ruled.as_ref().map_or(0.0, |ruled| ruled.column_left)),
        };
        let centimetre = units(10.0) * scale;
        let ticks = ticks(zero, (start, end), centimetre, on_screen(NUMBER_ROOM));
        let mut content = vec![
            div()
                .absolute()
                .size_full()
                .bg(theme.bar_fill())
                .border_b_1()
                .border_color(theme.border)
                .into_any_element(),
            band(start, end, theme.hover).into_any_element(),
            band(text_start, text_end, theme.page_colors(has_pages).paper)
                .debug_selector(|| "ruler-text".into())
                .border_x_1()
                .border_color(theme.muted)
                .into_any_element(),
        ];
        let marked = [Indent::Start, Indent::End, Indent::FirstLine];
        let marked = marked.map(|indent| ruled.as_ref()?.place_of(indent).map(shown));
        let stops = self.page.layout().tab_stops(self.page.selection().caret);
        let placed = |stop: &TabStop| {
            let place = ruled.as_ref()?.place_of_tab(stop.at)?;
            Some((stop.kind, shown(place)))
        };
        let placed: Vec<_> = stops.all().iter().filter_map(placed).collect();
        let is_free = |x: f32| {
            let of_stops = placed.iter().map(|(_, place)| *place);
            let mut marked = marked.into_iter().flatten().chain(of_stops);
            marked.all(|place| (place - x).abs() > on_screen(MARKER))
        };
        let numbers = ticks.iter().filter_map(|tick| {
            let number = tick
                .number
                .filter(|number| *number > 0 && is_free(tick.x))?;
            let room = on_screen(NUMBER_ROOM);
            Some(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .left(gpui::px(tick.x - room / 2.0))
                    .w(gpui::px(room))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(NUMBER_SIZE))
                    .text_color(theme.muted)
                    .child(number.to_string())
                    .into_any_element(),
            )
        });
        content.extend(numbers);
        let usual = ruled.as_ref().map(|ruled| ruled.usual_tabs(&stops));
        let usual: Vec<_> = usual.into_iter().flatten().map(shown).collect();
        let lines: Vec<_> = ticks.iter().filter(|tick| tick.number.is_none()).collect();
        let lines: Vec<_> = lines.iter().map(|tick| (tick.x, tick.is_long)).collect();
        let color = theme.muted;
        let drawn_ticks = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                for (x, is_long) in &lines {
                    let length = gpui::px(on_screen(if *is_long { LONG_TICK } else { SHORT_TICK }));
                    let corner = point(
                        bounds.left() + gpui::px(x.round()),
                        bounds.center().y - length / 2.0,
                    );
                    let area = Bounds::new(corner, size(gpui::px(1.0), length));
                    window.paint_quad(fill(area, color));
                }
                let length = gpui::px(on_screen(USUAL_STOP));
                let lowest = bounds.bottom() - gpui::px(around) - length;
                for x in &usual {
                    let corner = point(bounds.left() + gpui::px(x.round()), lowest);
                    let area = Bounds::new(corner, size(gpui::px(1.0), length));
                    window.paint_quad(fill(area, color));
                }
            },
        );
        content.push(drawn_ticks.absolute().size_full().into_any_element());
        if let Some(ruled) = ruled.as_ref().filter(|ruled| ruled.tab_at(0.0).is_some()) {
            content.push(Self::room_for_stops(ruled.text_edges().map(shown), cx));
        }
        let is_mirrored = ruled.is_some_and(|ruled| ruled.has_start_on_the_right());
        let held = self.ruler_pull.as_ref().filter(|pull| !pull.is_off);
        let held = held.and_then(|pull| pull.pulled_to.or(pull.former_stop));
        for (stop, (kind, place)) in stops.all().iter().zip(placed) {
            let is_held = held == Some(stop.at);
            content.push(Self::stop_on_ruler(
                (*stop, is_held, is_mirrored),
                (place, height),
                cx,
            ));
            if let Some((mark, value)) =
                pulled.filter(|(mark, _)| is_held && *mark == Mark::Stop(kind))
            {
                content.extend(self.pulled_value(mark, value, place, height, cx));
            }
        }
        for mark in MARGINS.into_iter().chain(INDENTS) {
            let place = match mark {
                Mark::Indent(indent) => ruled.as_ref().and_then(|ruled| ruled.place_of(indent)),
                Mark::Margin(side) => sheet.place_of(side),
                Mark::Stop(_) => None,
            };
            let Some(place) = place.map(shown) else {
                continue;
            };
            content.push(self.grip_on_ruler(mark, place, height, cx));
            if let Some((_, value)) = pulled.filter(|(pulled, _)| *pulled == mark) {
                content.extend(self.pulled_value(mark, value, place, height, cx));
            }
        }
        content
    }

    fn room_for_stops([left, right]: [f32; 2], cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("ruler-room")
            .debug_selector(|| "ruler-room".into())
            .absolute()
            .top_0()
            .h_full()
            .left(gpui::px(left))
            .w(gpui::px((right - left).max(0.0)))
            .tooltip(|window, cx| Tooltip::new("Add a tab stop").build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event, window, cx| view.add_on_ruler(event, window, cx)),
            )
            .into_any_element()
    }

    fn stop_on_ruler(
        (stop, is_held, is_mirrored): (TabStop, bool, bool),
        (place, height): (f32, f32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let color = if is_held { theme.accent } else { theme.text };
        let [wide, arm, line] = [STOP_GRIP, STOP, STOP_LINE].map(on_screen);
        let middle = wide / 2.0;
        let lowest = height - on_screen(AROUND_BAND);
        let part = |left: f32, top: f32, width: f32, height: f32| {
            div()
                .absolute()
                .left(gpui::px(left))
                .top(gpui::px(top))
                .w(gpui::px(width))
                .h(gpui::px(height))
                .bg(color)
        };
        let goes_right = match stop.kind {
            TabKind::Start => Some(!is_mirrored),
            TabKind::End => Some(is_mirrored),
            TabKind::Center | TabKind::Decimal => None,
        };
        let foot = match goes_right {
            Some(true) => middle - line / 2.0,
            Some(false) => middle + line / 2.0 - arm,
            None => middle - arm / 2.0 - line / 2.0,
        };
        let foot_width = if goes_right.is_some() {
            arm
        } else {
            arm + line
        };
        let has_dot = stop.kind == TabKind::Decimal;
        let dot = part(middle + line, lowest - arm, line, line);
        let mark = Mark::Stop(stop.kind);
        div()
            .id(("ruler-stop", (stop.at * 100.0) as usize))
            .debug_selector(move || format!("ruler-stop-{}", stop.at))
            .absolute()
            .occlude()
            .top_0()
            .h(gpui::px(height))
            .left(gpui::px(place - middle))
            .w(gpui::px(wide))
            .cursor(CursorStyle::ResizeLeftRight)
            .tooltip(move |window, cx| Tooltip::new(mark.hint()).build(window, cx))
            .child(part(middle - line / 2.0, lowest - arm, line, arm))
            .child(part(foot, lowest - line, foot_width, line))
            .children(has_dot.then_some(dot))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    if event.click_count == 2 {
                        view.turn_stop(stop, window, cx);
                    } else {
                        view.grab_stop(stop, event, window, cx);
                    }
                }),
            )
            .into_any_element()
    }

    fn change_stops(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl Fn(&TabStops) -> TabStops,
    ) {
        self.change(window, cx, |page| {
            let (document, selection) = (page.document(), page.selection());
            let edit = edit::change_tab_stops(document, selection, page.styles(), &change);
            page.commit_in_place(edit)
        });
    }

    fn turn_stop(&mut self, stop: TabStop, window: &mut Window, cx: &mut Context<Self>) {
        window.prevent_default();
        cx.stop_propagation();
        self.accept_composition(window, cx);
        let kind = stop.kind.next();
        self.change_stops(window, cx, |stops| stops.with(TabStop { kind, ..stop }));
    }

    fn grab_stop(
        &mut self,
        stop: TabStop,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        self.accept_composition(window, cx);
        let ruled = self.ruled();
        let place = ruled.and_then(|ruled| ruled.place_of_tab(stop.at));
        self.ruler_pull = place.map(|place| RulerPull {
            mark: Mark::Stop(stop.kind),
            from_mark: self.x_on_page(event.position.x) - place,
            pressed: event.position.x,
            sheet: self.sheet_on_ruler(ruled.as_ref()),
            ruled,
            pulled_to: None,
            former_stop: Some(stop.at),
            is_off: false,
        });
        cx.notify();
    }

    fn add_on_ruler(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        self.accept_composition(window, cx);
        let ruled = self.ruled();
        let x = self.x_on_page(event.position.x);
        let at = ruled.and_then(|ruled| ruled.tab_at(x));
        self.ruler_pull = at.map(|at| RulerPull {
            mark: Mark::Stop(TabKind::Start),
            from_mark: 0.0,
            pressed: event.position.x,
            sheet: self.sheet_on_ruler(ruled.as_ref()),
            ruled,
            pulled_to: Some(at),
            former_stop: None,
            is_off: false,
        });
        self.preview_stops(cx);
        cx.notify();
    }

    fn preview_stops(&mut self, cx: &mut Context<Self>) {
        let Some(pull) = &self.ruler_pull else {
            return;
        };
        let styles = self.page.shared_styles();
        self.page.end_preview();
        let shown = self.page.preview(|document, selection| {
            let change = |stops: &TabStops| pull.stops_after(stops);
            edit::change_tab_stops(document, selection, &styles, &change)
        });
        if let Err(refusal) = shown {
            cx.emit(Notice::from(&refusal));
        }
    }

    fn grip_on_ruler(
        &self,
        mark: Mark,
        place: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let is_pulled = self
            .ruler_pull
            .as_ref()
            .is_some_and(|pull| pull.mark == mark);
        let color = if is_pulled { theme.accent } else { theme.text };
        let grip = div()
            .id(mark.selector())
            .debug_selector(move || mark.selector().into())
            .absolute()
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .tooltip(move |window, cx| Tooltip::new(mark.hint()).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event, window, cx| {
                    view.grab_on_ruler(mark, event, window, cx);
                }),
            );
        let grip = match mark {
            Mark::Stop(_) => grip,
            Mark::Margin(side) => {
                let [outside, inside] = MARGIN_GRIP.map(on_screen);
                let before = if side == MarginSide::Left {
                    outside
                } else {
                    inside
                };
                grip.top_0()
                    .h(gpui::px(height))
                    .left(gpui::px(place - before))
                    .w(gpui::px(outside + inside))
            }
            Mark::Indent(indent) => {
                let wide = on_screen(MARKER_GRIP);
                let is_above = indent == Indent::FirstLine;
                let has_both_halves = indent == Indent::End;
                let half = height / 2.0;
                let marker = on_screen(MARKER);
                let tall = marker * 0.7;
                let shape = div()
                    .absolute()
                    .left(gpui::px((wide - marker) / 2.0))
                    .w(gpui::px(marker))
                    .h(gpui::px(tall))
                    .child(triangle(!is_above, color));
                let edge = gpui::px(on_screen(AROUND_BAND) / 2.0);
                let grip = grip.left(gpui::px(place - wide / 2.0)).w(gpui::px(wide));
                if is_above {
                    grip.top_0().h(gpui::px(half)).child(shape.top(edge))
                } else if has_both_halves {
                    grip.top_0().h(gpui::px(height)).child(shape.bottom(edge))
                } else {
                    grip.top(gpui::px(half))
                        .h(gpui::px(half))
                        .child(shape.bottom(edge))
                }
            }
        };
        grip.into_any_element()
    }

    fn pulled_value(
        &self,
        mark: Mark,
        value: f64,
        place: f32,
        height: f32,
        cx: &App,
    ) -> [AnyElement; 2] {
        let theme = Theme::of(cx);
        let line = div()
            .absolute()
            .top(gpui::px(height))
            .left(gpui::px(place.round()))
            .w(gpui::px(1.0))
            .h(gpui::px(self.view_height()))
            .bg(theme.accent);
        let beside = on_screen(BELOW_RULER);
        let latest = self.sight.width() - self.sight.covered().right - on_screen(ROOM_FOR_VALUE);
        let text = format!("{}: {value:.0} {}", mark.name(), mark.unit());
        let value = div()
            .debug_selector(|| "ruler-value".into())
            .absolute()
            .top(gpui::px(height + beside))
            .left(gpui::px((place + beside).min(latest)))
            .px(px(8.0))
            .py(px(3.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .text_size(small_font_size())
            .text_color(theme.text)
            .whitespace_nowrap()
            .child(text);
        [line.into_any_element(), value.into_any_element()]
    }

    fn x_on_page(&self, position: Pixels) -> f32 {
        self.on_page(point(position, self.area().origin.y)).x
    }

    fn grab_on_ruler(
        &mut self,
        mark: Mark,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        self.accept_composition(window, cx);
        let ruled = self.ruled();
        let sheet = self.sheet_on_ruler(ruled.as_ref());
        let place = match mark {
            Mark::Indent(indent) => ruled.and_then(|ruled| ruled.place_of(indent)),
            Mark::Margin(side) => sheet.place_of(side),
            Mark::Stop(_) => None,
        };
        self.ruler_pull = place.map(|place| RulerPull {
            mark,
            from_mark: self.x_on_page(event.position.x) - place,
            pressed: event.position.x,
            sheet,
            ruled,
            pulled_to: None,
            former_stop: None,
            is_off: false,
        });
        cx.notify();
    }

    fn pull_on_ruler(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drop_ruler_mark(cx);
            return;
        }
        let x = self.x_on_page(event.position.x);
        let below = f32::from(event.position.y - self.area().origin.y) / height();
        let Some(pull) = &mut self.ruler_pull else {
            return;
        };
        let is_stop = matches!(pull.mark, Mark::Stop(_));
        let is_off = is_stop && !(1.0 - HEIGHTS_TO_TAKE_OFF..=HEIGHTS_TO_TAKE_OFF).contains(&below);
        let was_off = std::mem::replace(&mut pull.is_off, is_off);
        if event.position.x == pull.pressed && pull.pulled_to.is_none() && !is_off {
            return;
        }
        let value = pull.value_at(x);
        if value == pull.pulled_to && is_off == was_off {
            return;
        }
        pull.pulled_to = value;
        if is_stop {
            self.preview_stops(cx);
            return cx.notify();
        }
        if let (Mark::Indent(indent), Some(points)) = (pull.mark, value) {
            let styles = self.page.shared_styles();
            let shown = self.page.preview(|document, selection| {
                indented(document, selection, &styles, (indent, points))
            });
            if let Err(refusal) = shown {
                cx.emit(Notice::from(&refusal));
            }
        }
        cx.notify();
    }

    fn let_go_on_ruler(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pull) = self.ruler_pull.take() else {
            return;
        };
        cx.notify();
        self.page.end_preview();
        let Some(value) = pull.pulled_to else {
            return;
        };
        match pull.mark {
            Mark::Stop(_) => self.change_stops(window, cx, |stops| pull.stops_after(stops)),
            Mark::Indent(indent) => self.change(window, cx, |page| {
                let (document, selection) = (page.document(), page.selection());
                let edit = indented(document, selection, page.styles(), (indent, value));
                page.commit_in_place(edit)
            }),
            Mark::Margin(side) => cx.emit(MarginPulled {
                side,
                millimetres: value,
            }),
        }
    }

    pub(super) fn drop_ruler_mark(&mut self, cx: &mut Context<Self>) -> bool {
        let was_pulled = self.ruler_pull.take().is_some();
        if was_pulled {
            self.page.end_preview();
            cx.notify();
        }
        was_pulled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(ticks: &[Tick]) -> Vec<u16> {
        ticks.iter().filter_map(|tick| tick.number).collect()
    }

    #[test]
    fn the_ruler_counts_from_the_text_to_both_sides() {
        let drawn = ticks(100.0, (0.0, 300.0), 40.0, 30.0);
        assert_eq!(numbers(&drawn), [1, 2, 0, 1, 2, 3, 4]);
        let places: Vec<_> = drawn.iter().map(|tick| tick.x).collect();
        assert!(places.contains(&60.0) && places.contains(&140.0));
        assert!(places.iter().all(|x| (0.0..300.0).contains(x)));
    }

    #[test]
    fn numbers_stay_apart_when_the_page_is_small_and_millimetres_come_when_it_is_large() {
        for centimetre in [3.0, 8.0, 16.0, 40.0, 200.0] {
            let drawn = ticks(0.0, (0.0, 1000.0), centimetre, 30.0);
            let numbered = drawn.iter().filter(|tick| tick.number.is_some());
            let places: Vec<_> = numbered.map(|tick| tick.x).collect();
            let apart = places.windows(2).all(|pair| pair[1] - pair[0] >= 29.9);
            assert!(apart && places.len() > 1, "{centimetre}");
        }
        let large = ticks(0.0, (0.0, 1000.0), 200.0, 30.0);
        assert!((large[2].x - large[1].x - 20.0).abs() < 0.01);
        assert!(large[4].is_long && !large[3].is_long);
    }

    #[test]
    fn a_margin_is_whole_and_leaves_room_for_the_text() {
        let sheet = Sheet {
            left: -units(25.0),
            width: units(120.0),
            margins: Some([units(25.0), units(20.0)]),
        };
        let at = |side, x| sheet.millimetres_at(side, x).unwrap();
        assert_eq!(at(MarginSide::Left, units(5.2)), 30.0);
        assert_eq!(at(MarginSide::Left, units(500.0)), 70.0);
        assert_eq!(at(MarginSide::Left, units(-500.0)), 0.0);
        assert_eq!(at(MarginSide::Right, units(80.0)), 15.0);
        let wider = sheet.with_margin(MarginSide::Right, 40.0);
        let place = wider.place_of(MarginSide::Right).unwrap();
        assert!((place - units(55.0)).abs() < 0.01);
    }
}
