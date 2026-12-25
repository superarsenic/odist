use super::dialogs::field;
use crate::theme::{FIELD_HEIGHT, FONT_SIZE, RADIUS, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyBinding, MouseButton, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, actions, div,
    prelude::FluentBuilder, px, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_component::select::{Select, SelectState};
use gpui_component::{IndexPath, Sizable};

actions!(number_field, [Larger, Smaller]);

const CONTEXT: &str = "ScribeNumber";
const LABEL_WIDTH: f32 = 112.0;
const DISABLED_OPACITY: f32 = 0.45;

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

    fn may_hold(&self, text: &str) -> bool {
        text.chars().all(|letter| {
            letter.is_ascii_digit()
                || matches!(letter, '.' | ',' | '-' | ' ')
                || self.unit.contains(letter)
        })
    }
}

pub struct NumberEdited(pub f64);

pub struct NumberField {
    kind: NumberKind,
    number: f64,
    is_enabled: bool,
    typed: Entity<InputState>,
    _typing: Subscription,
}

impl EventEmitter<NumberEdited> for NumberField {}

impl NumberField {
    pub fn new(kind: NumberKind, number: f64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let typed = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(move |text, _| kind.may_hold(text))
                .default_value(kind.written(number))
        });
        let typing = cx.subscribe_in(&typed, window, |field, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let number = field.typed_number(cx);
                field.edit(number, window, cx);
            }
        });
        Self {
            kind,
            number,
            is_enabled: true,
            typed,
            _typing: typing,
        }
    }

    pub fn show(
        &mut self,
        number: f64,
        is_enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.number != number {
            self.number = number;
            self.write(window, cx);
        }
        if self.is_enabled != is_enabled {
            self.is_enabled = is_enabled;
            cx.notify();
        }
    }

    fn write(&self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.kind.written(self.number);
        self.typed.update(cx, |typed, cx| {
            if typed.value() != text {
                typed.set_value(text, window, cx);
            }
        });
        cx.notify();
    }

    pub fn typed_number(&self, cx: &App) -> f64 {
        let typed = self.kind.read(&self.typed.read(cx).value());
        typed.unwrap_or(self.number)
    }

    fn edit(&mut self, number: f64, window: &mut Window, cx: &mut Context<Self>) {
        let number = self.kind.rounded(number);
        if self.is_enabled && self.kind.rounded(self.number) != number {
            self.number = number;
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
        let label = format!("{verb}: {}", self.kind.label);
        let selector = label.clone();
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
            .rounded(RADIUS)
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
        let label = self.kind.label;
        let unit = div().text_color(theme.muted).child(self.kind.unit);
        let input = Input::new(&self.typed)
            .role(Role::SpinButton)
            .aria_label(if self.kind.unit.is_empty() {
                label.to_owned()
            } else {
                format!("{label} ({})", self.kind.unit)
            })
            .text_center()
            .disabled(!self.is_enabled)
            .suffix(unit);
        div()
            .id(label)
            .debug_selector(move || format!("field-{label}"))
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

#[derive(Clone, Copy, Debug)]
pub struct ChoiceItem {
    index: usize,
    label: &'static str,
}

impl SearchableListItem for ChoiceItem {
    type Value = usize;

    fn title(&self) -> SharedString {
        self.label.into()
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
    let items = labels.iter().enumerate();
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
    label: &'static str,
    is_enabled: bool,
    cx: &App,
) -> AnyElement {
    let select = Select::new(choices)
        .accessibility_label(label)
        .disabled(!is_enabled)
        .small()
        .h(FIELD_HEIGHT)
        .bg(Theme::of(cx).control)
        .text_size(FONT_SIZE);
    div()
        .debug_selector(move || format!("field-{label}"))
        .w_full()
        .when(!is_enabled, |field| field.opacity(DISABLED_OPACITY))
        .child(select)
        .into_any_element()
}

pub fn labelled(label: &'static str, content: impl IntoElement, cx: &App) -> AnyElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .flex_none()
                .w(px(LABEL_WIDTH))
                .text_color(Theme::of(cx).muted)
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(content))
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
        assert!(margin.may_hold("25,4 mm"));
        assert!(!margin.may_hold("25 pt"));
    }
}
