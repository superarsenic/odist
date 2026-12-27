use super::fields::DISABLED_OPACITY;
use super::toolbar::{described, title_of};
use crate::theme::{Theme, field_height};
use crate::theme::{px, space};
use gpui::{
    AnyElement, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::checkbox::Checkbox;
use gpui_component::tooltip::Tooltip;
use odist_commands::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub command: &'static str,
    pub label: &'static str,
}

pub const fn action(command: &'static str, label: &'static str) -> Action {
    Action { command, label }
}

pub struct CommandAsked(pub &'static Command);

pub fn action_button<F: EventEmitter<CommandAsked>>(
    action: Action,
    is_enabled: bool,
    focus: Option<&FocusHandle>,
    cx: &mut Context<F>,
) -> Option<AnyElement> {
    let command = Command::find(action.command)?;
    let theme = Theme::of(cx);
    let hint = described(title_of(action.command), action.command, cx);
    let button = div()
        .id(action.command)
        .debug_selector(move || format!("action-{}", action.command))
        .role(Role::Button)
        .aria_label(action.label)
        .h(field_height())
        .px(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.control)
        .child(action.label)
        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .map(|button| {
            if is_enabled {
                button
                    .tab_index(0)
                    .hover(|style| style.bg(theme.hover))
                    .focus(|style| style.border_color(theme.accent))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(CommandAsked(command))))
            } else {
                button.opacity(DISABLED_OPACITY)
            }
        })
        .when_some(focus, |button, focus| {
            button.track_focus(&focus.clone().tab_stop(true))
        })
        .a11y_disabled(!is_enabled);
    Some(button.into_any_element())
}

pub fn in_two_columns(content: Vec<AnyElement>) -> AnyElement {
    div()
        .grid()
        .grid_cols(2)
        .gap(space(6.0))
        .children(content)
        .into_any_element()
}

pub fn command_switch<F: EventEmitter<CommandAsked>>(
    label: &'static str,
    is_on: bool,
    command: &'static str,
    cx: &mut Context<F>,
) -> AnyElement {
    let switch = Checkbox::new(label)
        .label(label)
        .checked(is_on)
        .on_click(cx.listener(move |_, _: &bool, _, cx| {
            if let Some(command) = Command::find(command) {
                cx.emit(CommandAsked(command));
            }
        }));
    div()
        .debug_selector(move || format!("switch-{label}"))
        .child(switch)
        .into_any_element()
}
