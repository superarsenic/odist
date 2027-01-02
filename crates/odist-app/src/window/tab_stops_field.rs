use super::button::button;
use super::fields::{
    Choices, DISABLED_OPACITY, NumberEdited, NumberField, NumberKind, Shown, choice_field, choices,
    labelled_in, show_choice,
};
use super::paragraph_fields::switch_button;
use super::toolbar::icon;
use crate::theme::{Theme, px, space};
use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    div, prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::select::{SelectEvent, SelectState};
use odist_core::style::{
    FURTHEST_TAB_STOP, MOST_TAB_STOPS, TabKind, TabStop, TabStops, USUAL_TAB_DISTANCE,
};

const LABEL: &str = "Tab stops";
const KINDS: [&str; 4] = ["Left", "Centre", "Right", "Decimal"];
const ROOM_FOR_KIND: f32 = 104.0;
const ICON: f32 = 14.0;
const PLACE: NumberKind = NumberKind {
    label: "Tab stop",
    least: 1.0,
    most: FURTHEST_TAB_STOP,
    step: 1.0,
    decimals: 1,
    unit: "pt",
};

pub struct TabStopsEdited(pub TabStops);

struct Row {
    place: Entity<NumberField>,
    kind: Entity<SelectState<Choices>>,
    _changes: [Subscription; 2],
}

pub struct TabStopsField {
    prefix: &'static str,
    stops: TabStops,
    is_changed: bool,
    is_enabled: bool,
    rows: Vec<Row>,
    add: FocusHandle,
    added: Option<f64>,
}

impl EventEmitter<TabStopsEdited> for TabStopsField {}

fn kind_at(index: usize) -> TabKind {
    TabKind::ALL.get(index).copied().unwrap_or_default()
}

fn index_of(kind: TabKind) -> usize {
    let mut kinds = TabKind::ALL.iter();
    kinds.position(|known| *known == kind).unwrap_or(0)
}

fn next_place(stops: &TabStops) -> f64 {
    let last = stops.all().last().map_or(0.0, |stop| stop.at);
    ((last / USUAL_TAB_DISTANCE).floor() + 1.0) * USUAL_TAB_DISTANCE
}

impl TabStopsField {
    pub fn new(prefix: &'static str, cx: &mut Context<Self>) -> Self {
        Self {
            prefix,
            stops: TabStops::default(),
            is_changed: false,
            is_enabled: true,
            rows: Vec::new(),
            add: cx.focus_handle(),
            added: None,
        }
    }

    pub fn show(
        &mut self,
        stops: &TabStops,
        (is_changed, is_enabled): (bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = stops.all().len();
        self.stops = stops.clone();
        self.is_changed = is_changed;
        self.is_enabled = is_enabled;
        self.rows.truncate(count);
        while self.rows.len() < count {
            let row = self.row(self.rows.len(), window, cx);
            self.rows.push(row);
        }
        for (row, stop) in self.rows.iter().zip(stops.all()) {
            row.place.update(cx, |field, cx| {
                field.show_as(PLACE, Shown::number(stop.at), is_enabled, window, cx);
            });
            show_choice(&row.kind, index_of(stop.kind), window, cx);
        }
        if let Some(added) = self.added.take() {
            let index = stops.all().iter().position(|stop| stop.at == added);
            if let Some(row) = index.and_then(|index| self.rows.get(index)) {
                window.focus(&row.place.focus_handle(cx), cx);
            }
        }
        cx.notify();
    }

    fn row(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let prefix = self.prefix;
        let place = cx.new(|cx| {
            NumberField::new(PLACE, PLACE.least, window, cx)
                .in_place(prefix)
                .named(format!("{} {}", PLACE.label, index + 1))
        });
        let kind = choices(&KINDS, 0, window, cx);
        let changes = [
            cx.subscribe(&place, move |field, _, edited: &NumberEdited, cx| {
                let at = edited.0;
                field.change(index, |stop| TabStop { at, ..stop }, cx);
            }),
            cx.subscribe(&kind, move |field, _, event, cx| {
                if let SelectEvent::Confirm(Some(chosen)) = event {
                    let kind = kind_at(*chosen);
                    field.change(index, |stop| TabStop { kind, ..stop }, cx);
                }
            }),
        ];
        Row {
            place,
            kind,
            _changes: changes,
        }
    }

    fn change(
        &self,
        index: usize,
        change: impl FnOnce(TabStop) -> TabStop,
        cx: &mut Context<Self>,
    ) {
        if let Some(stop) = self.stops.all().get(index).copied() {
            let changed = self.stops.without(stop.at).with(change(stop));
            cx.emit(TabStopsEdited(changed));
        }
    }

    fn remove(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(stop) = self.stops.all().get(index) {
            window.focus(&self.add, cx);
            cx.emit(TabStopsEdited(self.stops.without(stop.at)));
        }
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let at = next_place(&self.stops);
        self.added = Some(at);
        cx.emit(TabStopsEdited(self.stops.with(TabStop {
            at,
            kind: TabKind::Start,
        })));
    }

    pub fn unaccepted(&self, cx: &gpui::App) -> Option<TabStops> {
        let mut stops = self.stops.clone();
        for (row, stop) in self.rows.iter().zip(self.stops.all()) {
            if let Some(at) = row.place.read(cx).unaccepted(cx) {
                stops = stops.without(stop.at).with(TabStop { at, ..*stop });
            }
        }
        (stops != self.stops).then_some(stops)
    }

    fn can_add(&self) -> bool {
        let has_room = self.stops.all().len() < MOST_TAB_STOPS;
        self.is_enabled && has_room && next_place(&self.stops) <= FURTHEST_TAB_STOP
    }
}

impl Render for TabStopsField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let prefix = self.prefix;
        let can_add = self.can_add();
        let add = button((prefix, 0_usize), "Add tab stop", &self.add, cx)
            .debug_selector(move || format!("{prefix}add-tab-stop"))
            .when(!can_add, |shown| shown.opacity(DISABLED_OPACITY))
            .when(can_add, |shown| {
                shown.on_click(cx.listener(|field, _, _, cx| field.add(cx)))
            })
            .a11y_disabled(!can_add);
        let mut rows = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            let number = index + 1;
            let kind = choice_field(&row.kind, prefix, "Kind of tab stop", self.is_enabled, cx);
            let remove = switch_button(
                format!("{prefix}remove-tab-stop-{number}"),
                format!("Remove tab stop {number}"),
                false,
                cx,
            )
            .child(icon("trash", ICON, theme.muted))
            .when(self.is_enabled, |shown| {
                shown.on_click(cx.listener(move |field, _, window, cx| {
                    field.remove(index, window, cx);
                }))
            })
            .a11y_disabled(!self.is_enabled);
            let row = div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(div().flex_1().min_w_0().child(row.place.clone()))
                .child(
                    div()
                        .debug_selector(move || format!("{prefix}tab-stop-kind-{number}"))
                        .flex_none()
                        .w(px(ROOM_FOR_KIND))
                        .child(kind),
                )
                .child(remove);
            rows.push(row);
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .child(labelled_in(
                prefix,
                LABEL,
                self.is_changed,
                div().flex().child(add),
                cx,
            ))
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_stop_comes_after_the_last_one() {
        let at = |place| {
            TabStops::default().with(TabStop {
                at: place,
                kind: TabKind::Start,
            })
        };
        assert_eq!(next_place(&TabStops::default()), USUAL_TAB_DISTANCE);
        assert_eq!(next_place(&at(72.0)), 108.0);
        assert_eq!(next_place(&at(80.0)), 108.0);
    }

    #[test]
    fn every_kind_of_stop_can_be_chosen() {
        assert_eq!(KINDS.len(), TabKind::ALL.len());
        for kind in TabKind::ALL {
            assert_eq!(kind_at(index_of(kind)), kind);
        }
    }
}
