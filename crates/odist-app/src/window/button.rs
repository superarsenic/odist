use crate::theme::px;
use crate::theme::{Theme, field_height, font_size};
use gpui::{
    App, Div, ElementId, FocusHandle, InteractiveElement, ParentElement, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use gpui_component::{Icon, IconName, Sizable};

const TICK_MARK: f32 = 16.0;

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    cx: &App,
) -> Stateful<Div> {
    let theme = Theme::of(cx);
    let label = label.into();
    let selector = label.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(label.clone())
        .track_focus(&focus.clone().tab_stop(true))
        .h(field_height())
        .px(px(14.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.control)
        .text_size(font_size())
        .text_color(theme.text)
        .hover(|style| style.bg(theme.hover))
        .active(|style| style.bg(theme.pressed))
        .focus(|style| style.border_color(theme.accent))
        .child(label)
}

pub fn tick_mark(is_on: bool, cx: &App) -> Div {
    let theme = Theme::of(cx);
    div()
        .flex_none()
        .size(px(TICK_MARK))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.small_radius)
        .border_1()
        .border_color(if is_on { theme.accent } else { theme.muted })
        .when(is_on, |mark| {
            mark.bg(theme.accent).child(
                Icon::new(IconName::Check)
                    .xsmall()
                    .text_color(theme.accent_text),
            )
        })
}
