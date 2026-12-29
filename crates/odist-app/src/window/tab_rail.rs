use super::toolbar::{frame, icon};
use crate::theme::Theme;
use crate::theme::{px, space};
use gpui::{
    App, Div, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    Stateful, StatefulInteractiveElement, Styled, div,
};

pub const RAIL: f32 = 40.0;
const BUTTON: f32 = 30.0;
const ICON: f32 = 18.0;
const LETTER: f32 = 15.0;

pub struct RailTab<'a> {
    pub id: String,
    pub label: String,
    pub hint: String,
    pub icon: Option<&'static str>,
    pub is_shown: bool,
    pub focus: &'a FocusHandle,
}

pub fn rail_tab(tab: RailTab<'_>, cx: &App) -> Stateful<Div> {
    let theme = Theme::of(cx);
    let color = if tab.is_shown {
        theme.accent
    } else {
        theme.text
    };
    let first = tab.label.chars().next().unwrap_or_default();
    let face = match tab.icon {
        Some(name) => icon(name, ICON, color).into_any_element(),
        None => div()
            .text_size(px(LETTER))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color)
            .child(first.to_uppercase().to_string())
            .into_any_element(),
    };
    frame(tab.id, tab.label, Some(tab.hint), true, tab.is_shown, cx)
        .role(Role::Tab)
        .aria_selected(tab.is_shown)
        .track_focus(tab.focus)
        .border_1()
        .border_color(theme.border.opacity(0.0))
        .focus(|style| style.border_color(theme.accent))
        .w(px(BUTTON))
        .child(face)
}

pub fn rail(
    id: &'static str,
    handles: Vec<FocusHandle>,
    tabs: Vec<Stateful<Div>>,
    cx: &App,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::TabList)
        .flex_none()
        .w(px(RAIL))
        .h_full()
        .pt(space(10.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .border_color(Theme::of(cx).border)
        .on_key_down(move |event, window, cx| {
            let focused = handles.iter().position(|handle| handle.is_focused(window));
            let next = match (event.keystroke.key.as_str(), focused) {
                ("up", Some(index)) => index.checked_sub(1),
                ("down", Some(index)) => Some(index + 1),
                _ => return,
            };
            cx.stop_propagation();
            if let Some(handle) = next.and_then(|next| handles.get(next)) {
                window.focus(handle, cx);
            }
        })
        .children(tabs)
}
