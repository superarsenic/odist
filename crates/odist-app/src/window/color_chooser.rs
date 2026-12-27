use super::dialogs::field;
use crate::theme::{FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, canvas, div,
    prelude::FluentBuilder, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::tooltip::Tooltip;
use odist_core::ColorChoice;

actions!(
    color_chooser,
    [NextColor, PreviousColor, PickColor, OtherPart, Dismiss]
);

const CONTEXT: &str = "OdistColors";
const SWATCH: f32 = 22.0;
const WIDTH: f32 = 244.0;
const LONGEST_CODE: usize = 7;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("right", NextColor, Some(CONTEXT)),
        KeyBinding::new("left", PreviousColor, Some(CONTEXT)),
        KeyBinding::new("enter", PickColor, Some(CONTEXT)),
        KeyBinding::new("space", PickColor, Some(CONTEXT)),
        KeyBinding::new("tab", OtherPart, Some(CONTEXT)),
        KeyBinding::new("shift-tab", OtherPart, Some(CONTEXT)),
    ]);
}

pub enum ColorEvent {
    Picked(Option<ColorChoice>),
    Dismissed,
}

#[derive(Clone, Debug)]
pub struct Swatch {
    pub choice: Option<ColorChoice>,
    pub label: String,
    pub shown: Option<Hsla>,
}

pub struct ColorChooser {
    title: &'static str,
    swatches: Vec<Swatch>,
    selected: usize,
    focus: FocusHandle,
    code: Entity<InputState>,
    _typing: Subscription,
}

impl EventEmitter<ColorEvent> for ColorChooser {}

fn is_part_of_code(text: &str) -> bool {
    let digits = text.strip_prefix('#').unwrap_or(text);
    text.len() <= LONGEST_CODE && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn color_of_code(text: &str) -> Option<ColorChoice> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    ColorChoice::from_text(&format!("#{digits}"))
}

impl ColorChooser {
    pub fn new(
        title: &'static str,
        swatches: Vec<Swatch>,
        current: Option<ColorChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let selected = swatches.iter().position(|swatch| swatch.choice == current);
        let code = match current {
            Some(ColorChoice::Exact(exact)) => exact.text(),
            _ => String::new(),
        };
        let code = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| is_part_of_code(text))
                .placeholder("#rrggbb")
                .default_value(code)
        });
        let typing = cx.subscribe(&code, |_, code, event: &InputEvent, cx| {
            let is_entered = matches!(event, InputEvent::PressEnter { .. });
            let color = color_of_code(&code.read(cx).value());
            if let Some(color) = color.filter(|_| is_entered) {
                cx.emit(ColorEvent::Picked(Some(color)));
            }
        });
        Self {
            title,
            swatches,
            selected: selected.unwrap_or(0),
            focus: cx.focus_handle(),
            code,
            _typing: typing,
        }
    }

    fn step(&mut self, by: usize, cx: &mut Context<Self>) {
        self.selected = (self.selected + by) % self.swatches.len();
        cx.notify();
    }

    fn pick(&self, index: usize, cx: &mut Context<Self>) {
        cx.emit(ColorEvent::Picked(self.swatches[index].choice));
    }

    fn swatch(&self, index: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let swatch = &self.swatches[index];
        let is_selected = index == self.selected;
        let is_marked = is_selected && self.focus.is_focused(window);
        let label = swatch.label.clone();
        let (selector, hint) = (label.clone(), label.clone());
        div()
            .id(("swatch", index))
            .debug_selector(move || format!("swatch-{selector}"))
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_selected(is_selected)
            .when(
                is_marked,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .size(px(SWATCH))
            .rounded(theme.small_radius)
            .map(|swatch| {
                if is_selected {
                    swatch.border_2().border_color(theme.accent)
                } else {
                    swatch.border_1().border_color(theme.muted)
                }
            })
            .map(|shown| match swatch.shown {
                Some(color) => shown.bg(color),
                None => shown.child(struck_out(theme.muted)),
            })
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .on_click(cx.listener(move |chooser, _, _, cx| chooser.pick(index, cx)))
            .into_any_element()
    }
}

fn struck_out(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let mut line = gpui::PathBuilder::stroke(px(1.0));
            line.move_to(bounds.bottom_left());
            line.line_to(bounds.top_right());
            if let Ok(line) = line.build() {
                window.paint_path(line, color);
            }
        },
    )
    .size_full()
}

impl Focusable for ColorChooser {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ColorChooser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let last = self.swatches.len() - 1;
        let mut swatches = Vec::new();
        for index in 0..=last {
            swatches.push(self.swatch(index, window, cx));
        }
        let code = Input::new(&self.code).aria_label("Colour code");
        let code = field(&self.code, code, window, cx);
        div()
            .id("colors")
            .debug_selector(|| "colors".into())
            .role(Role::Dialog)
            .aria_label(self.title)
            .key_context(CONTEXT)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(ColorEvent::Dismissed)))
            .on_action(cx.listener(|chooser, _: &NextColor, _, cx| chooser.step(1, cx)))
            .on_action(cx.listener(move |chooser, _: &PreviousColor, _, cx| {
                chooser.step(last, cx);
            }))
            .on_action(cx.listener(|chooser, _: &PickColor, window, cx| {
                if chooser.focus.is_focused(window) {
                    chooser.pick(chooser.selected, cx);
                }
            }))
            .on_action(cx.listener(|chooser, _: &OtherPart, window, cx| {
                let other = if chooser.focus.is_focused(window) {
                    chooser.code.focus_handle(cx)
                } else {
                    chooser.focus.clone()
                };
                window.focus(&other, cx);
                cx.notify();
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(ColorEvent::Dismissed)))
            .occlude()
            .w(px(WIDTH))
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .rounded(theme.popup_radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popup)
            .shadow_lg()
            .text_size(FONT_SIZE)
            .text_color(theme.text)
            .child(
                div()
                    .id("swatches")
                    .role(Role::ListBox)
                    .aria_label(self.title)
                    .track_focus(&self.focus)
                    .flex()
                    .gap(px(5.0))
                    .children(swatches),
            )
            .child(div().flex().child(code))
    }
}
