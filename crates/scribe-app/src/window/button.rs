use crate::theme::{FIELD_HEIGHT, FONT_SIZE, RADIUS, Theme};
use gpui::{
    App, Div, ElementId, FocusHandle, InteractiveElement, ParentElement, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};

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
        .h(FIELD_HEIGHT)
        .px(px(14.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(RADIUS)
        .border_1()
        .border_color(theme.border)
        .bg(theme.control)
        .text_size(FONT_SIZE)
        .text_color(theme.text)
        .hover(|style| style.bg(theme.hover))
        .active(|style| style.bg(theme.pressed))
        .focus(|style| style.border_color(theme.accent))
        .child(label)
}
