use super::fields::DISABLED_OPACITY;
use crate::theme::px;
use crate::theme::{Theme, field_height, small_font_size};
use gpui::{
    AnyElement, Context, EventEmitter, FocusHandle, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Role, StatefulInteractiveElement, Styled, Toggled, Window,
    div, prelude::FluentBuilder, svg,
};
use gpui_base::A11yDisabledExt;
use gpui_component::tooltip::Tooltip;

const SWATCH: f32 = 20.0;
const CARD_WIDTH: f32 = 92.0;
const CARD_HEIGHT: f32 = 56.0;
const PANEL_OF_CARD: f32 = 22.0;
const LINE: f32 = 3.0;

pub enum Face {
    Word(Pixels),
    Color(Hsla),
    OwnColor(Hsla),
    Scheme(Box<Theme>),
}

pub struct Offered<E> {
    pub name: &'static str,
    pub face: Face,
    pub is_chosen: bool,
    pub is_possible: bool,
    pub asks: E,
}

fn line(width: f32, color: Hsla) -> impl IntoElement {
    div().w(px(width)).h(px(LINE)).bg(color)
}

pub fn picture_of(scheme: &Theme, radius: Pixels) -> impl IntoElement + use<> {
    let page = scheme.page_colors(true);
    div()
        .w(px(CARD_WIDTH))
        .h(px(CARD_HEIGHT))
        .flex()
        .overflow_hidden()
        .rounded(radius)
        .border_1()
        .border_color(scheme.border)
        .bg(scheme.desk)
        .child(
            div()
                .w(px(PANEL_OF_CARD))
                .h_full()
                .pt(px(9.0))
                .pl(px(5.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .bg(scheme.surface)
                .border_r_1()
                .border_color(scheme.border)
                .child(line(11.0, scheme.accent))
                .child(line(9.0, scheme.muted))
                .child(line(11.0, scheme.muted)),
        )
        .child(
            div()
                .flex_1()
                .mt(px(8.0))
                .mx(px(9.0))
                .pt(px(8.0))
                .pl(px(7.0))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .bg(page.paper)
                .child(line(22.0, page.accent))
                .child(line(34.0, page.text))
                .child(line(28.0, page.text)),
        )
}

fn stepped<E: Copy>(offered: &[(E, bool)], chosen: usize, key: &str) -> Option<E> {
    let possible = |place: &usize| offered.get(*place).is_some_and(|(_, possible)| *possible);
    let next = match key {
        "right" | "down" => (chosen + 1..offered.len()).find(possible),
        "left" | "up" => (0..chosen).rev().find(possible),
        _ => None,
    };
    next.map(|place| offered[place].0)
}

fn is_step(key: &str) -> bool {
    matches!(key, "right" | "down" | "left" | "up")
}

fn choice<T, E>(
    offered: Offered<E>,
    focus: &FocusHandle,
    is_focused: bool,
    cx: &mut Context<T>,
) -> AnyElement
where
    T: EventEmitter<E>,
    E: Copy + 'static,
{
    let theme = Theme::of(cx);
    let Offered {
        name,
        face,
        is_chosen,
        is_possible,
        asks,
    } = offered;
    let is_word = matches!(face, Face::Word(_));
    let is_color = matches!(face, Face::Color(_) | Face::OwnColor(_));
    let radius = match face {
        Face::Word(radius) => radius,
        _ => theme.radius,
    };
    let clear = theme.border.opacity(0.0);
    let shown = div()
        .id(name)
        .debug_selector(move || format!("preference-{name}"))
        .role(Role::RadioButton)
        .aria_label(name)
        .aria_toggled(Toggled::from(is_chosen))
        .when(
            is_chosen,
            StatefulInteractiveElement::aria_active_descendant,
        )
        .flex_none()
        .rounded(radius)
        .border_1()
        .border_color(match (is_chosen && is_focused, is_word) {
            (true, _) => theme.accent,
            (false, true) => theme.border,
            (false, false) => clear,
        })
        .map(|shown| {
            if is_chosen {
                shown.bg(theme.accent_soft).text_color(theme.accent)
            } else if is_word {
                shown.bg(theme.control)
            } else {
                shown
            }
        })
        .when(is_possible && !is_chosen, |shown| {
            shown.hover(|style| style.bg(theme.hover))
        })
        .when(is_color, |shown| {
            shown.tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
        });
    let shown = match face {
        Face::Word(_) => shown
            .h(field_height())
            .px(px(14.0))
            .flex()
            .items_center()
            .child(name),
        Face::Color(color) => shown.p(px(3.0)).child(
            div()
                .size(px(SWATCH))
                .rounded(theme.radius.min(px(SWATCH / 2.0)))
                .bg(color),
        ),
        Face::OwnColor(color) => shown.p(px(3.0)).child(
            div()
                .size(px(SWATCH))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius.min(px(SWATCH / 2.0)))
                .border_2()
                .border_color(color)
                .child(
                    svg()
                        .path("icons/plus.svg")
                        .size(px(12.0))
                        .text_color(theme.text),
                ),
        ),
        Face::Scheme(scheme) => shown
            .p(px(4.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(picture_of(&scheme, theme.small_radius))
            .child(div().text_size(small_font_size()).child(name)),
    };
    if !is_possible {
        return shown
            .opacity(DISABLED_OPACITY)
            .a11y_disabled(true)
            .into_any_element();
    }
    let focus = focus.clone();
    shown
        .on_click(cx.listener(move |_, _, window, cx| {
            window.focus(&focus, cx);
            cx.emit(asks);
        }))
        .into_any_element()
}

pub fn choice_row<T, E>(
    name: &'static str,
    offered: Vec<Offered<E>>,
    focus: &FocusHandle,
    window: &Window,
    cx: &mut Context<T>,
) -> AnyElement
where
    T: EventEmitter<E>,
    E: Copy + 'static,
{
    let is_focused = focus.is_focused(window);
    let chosen = offered.iter().position(|offered| offered.is_chosen);
    let chosen = chosen.unwrap_or(0);
    let steps: Vec<_> = offered
        .iter()
        .map(|offered| (offered.asks, offered.is_possible))
        .collect();
    let mut choices = Vec::new();
    for offered in offered {
        choices.push(choice(offered, focus, is_focused, cx));
    }
    div()
        .id(name)
        .role(Role::RadioGroup)
        .aria_label(name)
        .track_focus(focus)
        .on_key_down(cx.listener(move |_, event: &KeyDownEvent, _, cx| {
            let key = event.keystroke.key.as_str();
            if is_step(key) {
                cx.stop_propagation();
                if let Some(asks) = stepped(&steps, chosen, key) {
                    cx.emit(asks);
                }
            }
        }))
        .flex()
        .flex_wrap()
        .gap(px(6.0))
        .children(choices)
        .a11y_disabled(false)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_skip_choices_that_are_not_offered_and_stop_at_the_ends() {
        let offered = [('a', true), ('b', false), ('c', true)];
        assert_eq!(stepped(&offered, 0, "right"), Some('c'));
        assert_eq!(stepped(&offered, 2, "left"), Some('a'));
        assert_eq!(stepped(&offered, 2, "down"), None);
        assert_eq!(stepped(&offered, 0, "up"), None);
        assert_eq!(stepped(&offered, 0, "enter"), None);
    }
}
