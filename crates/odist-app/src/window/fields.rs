use super::dialogs::field;
use super::word_count::grouped;
use crate::theme::{Theme, field_height, font_size, small_font_size};
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyBinding, MouseButton, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, actions, div,
    prelude::FluentBuilder, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_component::select::{Select, SelectState};
use gpui_component::{IndexPath, Sizable};

actions!(number_field, [Larger, Smaller]);

const CONTEXT: &str = "OdistNumber";
const MIXED: &str = "Mixed";
const UNITS: [&str; 3] = ["mm", "pt", "%"];
const LABEL_WIDTH: f32 = 112.0;
const NOTHING: f64 = 0.0;
pub const DISABLED_OPACITY: f32 = 0.45;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", Larger, Some(CONTEXT)),
        KeyBinding::new("down", Smaller, Some(CONTEXT)),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberKind {
    pub label: &'static str,
    pub least: f64,
    pub most: f64,
    pub step: f64,
    pub decimals: u8,
    pub unit: &'static str,
}

impl NumberKind {
    fn rounded(&self, number: f64) -> f64 {
        let factor = 10f64.powi(self.decimals.into());
        (number.clamp(self.least, self.most) * factor).round() / factor
    }

    fn written(&self, number: f64) -> String {
        format!("{}", self.rounded(number))
    }

    fn read(&self, text: &str) -> Option<f64> {
        let digits = text.trim().trim_end_matches(self.unit).trim();
        let number: f64 = digits.replace(',', ".").parse().ok()?;
        number.is_finite().then(|| self.rounded(number))
    }
}

fn written_count(number: f64) -> String {
    if number == NOTHING {
        return String::new();
    }
    grouped(number as usize)
}

fn read_count(text: &str) -> Option<f64> {
    let is_digit = |letter: &char| letter.is_ascii_digit();
    let digits: String = text.chars().filter(is_digit).collect();
    if digits.is_empty() {
        return text.trim().is_empty().then_some(NOTHING);
    }
    digits.parse().ok()
}

fn may_hold_number(text: &str) -> bool {
    let is_part_of_unit = |letter| UNITS.iter().any(|unit| unit.contains(letter));
    text.chars().all(|letter| {
        letter.is_ascii_digit()
            || matches!(letter, '.' | ',' | '-' | ' ')
            || is_part_of_unit(letter)
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    number: f64,
    is_mixed: bool,
}

impl Shown {
    pub const fn number(number: f64) -> Self {
        Self {
            number,
            is_mixed: false,
        }
    }

    pub const fn mixed(usual: f64) -> Self {
        Self {
            number: usual,
            is_mixed: true,
        }
    }
}

pub struct NumberEdited(pub f64);

pub struct NumberField {
    kind: NumberKind,
    place: SharedString,
    own_name: Option<SharedString>,
    shown: Shown,
    is_enabled: bool,
    is_count: bool,
    typed: Entity<InputState>,
    _typing: Subscription,
}

impl EventEmitter<NumberEdited> for NumberField {}

impl NumberField {
    pub fn new(kind: NumberKind, number: f64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::or_without(kind, number, MIXED, window, cx)
    }

    pub fn or_without(
        kind: NumberKind,
        number: f64,
        without: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let typed = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(move |text, _| may_hold_number(text))
                .placeholder(without)
                .default_value(kind.written(number))
        });
        let typing = cx.subscribe_in(&typed, window, |field, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                match field.typed(cx) {
                    Some(number) => field.edit(number, window, cx),
                    None => field.write(window, cx),
                }
            }
        });
        Self {
            kind,
            place: SharedString::default(),
            own_name: None,
            shown: Shown::number(number),
            is_enabled: true,
            is_count: false,
            typed,
            _typing: typing,
        }
    }

    pub fn count(
        kind: NumberKind,
        without: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = Self {
            is_count: true,
            ..Self::or_without(kind, NOTHING, without, window, cx)
        };
        field.write(window, cx);
        field
    }

    pub fn show(
        &mut self,
        number: f64,
        is_enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_as(self.kind, Shown::number(number), is_enabled, window, cx);
    }

    pub fn show_as(
        &mut self,
        kind: NumberKind,
        shown: Shown,
        is_enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shown != shown || self.kind != kind {
            self.shown = shown;
            self.kind = kind;
            self.write(window, cx);
        }
        if self.is_enabled != is_enabled {
            self.is_enabled = is_enabled;
            cx.notify();
        }
    }

    fn write(&self, window: &mut Window, cx: &mut Context<Self>) {
        let text = if self.shown.is_mixed {
            String::new()
        } else if self.is_count {
            written_count(self.shown.number)
        } else {
            self.kind.written(self.shown.number)
        };
        self.typed.update(cx, |typed, cx| {
            if typed.value() != text {
                typed.set_value(text, window, cx);
            }
        });
        cx.notify();
    }

    pub fn typed_number(&self, cx: &App) -> f64 {
        self.typed(cx).unwrap_or(self.shown.number)
    }

    fn typed(&self, cx: &App) -> Option<f64> {
        let text = self.typed.read(cx).value();
        if self.is_count {
            return read_count(&text).map(|number| self.kind.rounded(number));
        }
        self.kind.read(&text)
    }

    pub fn unaccepted(&self, cx: &App) -> Option<f64> {
        let typed = self.typed(cx)?;
        self.is_other(typed).then_some(typed)
    }

    fn is_other(&self, number: f64) -> bool {
        let is_shown = !self.shown.is_mixed && self.kind.rounded(self.shown.number) == number;
        self.is_enabled && !is_shown
    }

    pub fn label(&self) -> &'static str {
        self.kind.label
    }

    #[must_use]
    pub fn in_place(mut self, place: impl Into<SharedString>) -> Self {
        self.place = place.into();
        self
    }

    #[must_use]
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.own_name = Some(name.into());
        self
    }

    fn name(&self) -> SharedString {
        let own = self.own_name.clone();
        own.unwrap_or_else(|| self.kind.label.into())
    }

    fn edit(&mut self, number: f64, window: &mut Window, cx: &mut Context<Self>) {
        let number = self.kind.rounded(number);
        if self.is_other(number) {
            self.shown = Shown::number(number);
            cx.emit(NumberEdited(number));
        }
        self.write(window, cx);
    }

    fn step(&mut self, by: f64, window: &mut Window, cx: &mut Context<Self>) {
        let number = self.typed_number(cx) + by * self.kind.step;
        self.edit(number, window, cx);
    }

    fn step_button(&self, by: f64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let (icon, verb) = if by > 0.0 {
            ("icons/plus.svg", "Increase")
        } else {
            ("icons/minus.svg", "Decrease")
        };
        let label = format!("{verb}: {}", self.name());
        let selector = format!("{}{label}", self.place);
        div()
            .id(verb)
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(label)
            .size(px(26.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .hover(|style| style.bg(theme.hover))
            .child(svg().path(icon).size(px(12.0)).text_color(theme.muted))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |field, _, window, cx| field.step(by, window, cx)))
    }
}

impl Focusable for NumberField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.typed.focus_handle(cx)
    }
}

impl Render for NumberField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let (label, place) = (self.name(), self.place.clone());
        let unit = div().text_color(theme.muted).child(self.kind.unit);
        let input = Input::new(&self.typed)
            .role(Role::SpinButton)
            .aria_label(if self.kind.unit.is_empty() {
                label.to_string()
            } else {
                format!("{label} ({})", self.kind.unit)
            })
            .text_center()
            .disabled(!self.is_enabled)
            .suffix(unit);
        div()
            .id(label.clone())
            .debug_selector(move || format!("{place}field-{label}"))
            .key_context(CONTEXT)
            .on_action(cx.listener(|field, _: &Larger, window, cx| field.step(1.0, window, cx)))
            .on_action(cx.listener(|field, _: &Smaller, window, cx| {
                field.step(-1.0, window, cx);
            }))
            .w_full()
            .flex()
            .items_center()
            .gap(px(2.0))
            .when(!self.is_enabled, |field| field.opacity(DISABLED_OPACITY))
            .child(field(&self.typed, input, window, cx).min_w_0())
            .when(self.is_enabled, |field| {
                field
                    .child(self.step_button(-1.0, cx))
                    .child(self.step_button(1.0, cx))
            })
    }
}

#[derive(Clone, Debug)]
pub struct ChoiceItem {
    index: usize,
    label: SharedString,
}

impl SearchableListItem for ChoiceItem {
    type Value = usize;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &usize {
        &self.index
    }
}

pub type Choices = SearchableVec<ChoiceItem>;

pub fn choices(
    labels: &[&'static str],
    chosen: usize,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SelectState<Choices>> {
    named_choices(labels.iter().copied(), chosen, window, cx)
}

pub fn named_choices(
    labels: impl IntoIterator<Item = impl Into<SharedString>>,
    chosen: usize,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SelectState<Choices>> {
    let items = labels.into_iter().map(Into::into).enumerate();
    let items: Vec<_> = items
        .map(|(index, label)| ChoiceItem { index, label })
        .collect();
    cx.new(|cx| {
        let chosen = Some(IndexPath::default().row(chosen));
        SelectState::new(SearchableVec::new(items), chosen, window, cx)
    })
}

pub fn show_choice(
    choices: &Entity<SelectState<Choices>>,
    chosen: usize,
    window: &mut Window,
    cx: &mut App,
) {
    choices.update(cx, |choices, cx| {
        if choices.selected_value() != Some(&chosen) {
            choices.set_selected_value(&chosen, window, cx);
        }
    });
}

pub fn choice_field(
    choices: &Entity<SelectState<Choices>>,
    place: &'static str,
    label: &'static str,
    is_enabled: bool,
    cx: &App,
) -> AnyElement {
    let select = Select::new(choices)
        .accessibility_label(label)
        .disabled(!is_enabled)
        .small()
        .h(field_height())
        .bg(Theme::of(cx).control)
        .text_size(font_size());
    div()
        .debug_selector(move || format!("{place}field-{label}"))
        .w_full()
        .when(!is_enabled, |field| field.opacity(DISABLED_OPACITY))
        .child(select)
        .into_any_element()
}

pub fn labelled(label: impl Into<SharedString>, content: impl IntoElement, cx: &App) -> AnyElement {
    labelled_in("", label, false, content, cx)
}

pub fn labelled_in(
    place: &'static str,
    label: impl Into<SharedString>,
    is_changed: bool,
    content: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let label = label.into();
    let selector = label.clone();
    let theme = Theme::of(cx);
    let color = if is_changed {
        theme.accent
    } else {
        theme.muted
    };
    let state = if is_changed { "changed" } else { "usual" };
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(space(12.0))
        .child(
            div()
                .flex_none()
                .w(px(LABEL_WIDTH))
                .text_color(color)
                .debug_selector(move || format!("{place}{state}-{selector}"))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(content))
        .into_any_element()
}

pub fn section(title: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .pt(space(10.0))
        .text_size(small_font_size())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(Theme::of(cx).muted)
        .child(title.into())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_with_units_and_kept_within_their_limits() {
        let margin = NumberKind {
            label: "Top margin",
            least: 0.0,
            most: 100.0,
            step: 1.0,
            decimals: 1,
            unit: "mm",
        };
        for (text, number) in [
            ("25.44", Some(25.4)),
            ("25,4 mm", Some(25.4)),
            ("300", Some(100.0)),
            ("-3", Some(0.0)),
            ("", None),
            ("mm", None),
        ] {
            assert_eq!(margin.read(text), number, "{text}");
        }
        assert_eq!(margin.written(25.4), "25.4");
        assert_eq!(margin.written(8.0), "8");
        for (text, number) in [
            ("2,000", Some(2_000.0)),
            ("2.000", Some(2_000.0)),
            ("80 000", Some(80_000.0)),
            ("", Some(0.0)),
            (",", None),
        ] {
            assert_eq!(read_count(text), number, "{text}");
        }
        assert_eq!(written_count(80_000.0), "80,000");
        assert_eq!(written_count(0.0), "");
        assert!(may_hold_number("25,4 mm"));
        assert!(!may_hold_number("25 inches"));
    }
}
