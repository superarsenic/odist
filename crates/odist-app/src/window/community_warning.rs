use super::button::{button, tick_mark};
use super::dialogs::{Dismiss, frame, heading};
use super::fields::DISABLED_OPACITY;
use crate::theme::{Theme, space};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Toggled, Window, div,
    prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;

const WIDTH: f32 = 460.0;
const TITLE: &str = "Enable community extensions?";
const WARNING: &str = "Community extensions are made by other people. They may contain vulnerabilities or malicious code. Install only extensions from people you trust.";
const UNDERSTOOD: &str = "I understand";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommunityAnswer {
    Enable,
    Cancel,
}

pub struct CommunityWarning {
    is_understood: bool,
    container: FocusHandle,
    understood: FocusHandle,
    enable: FocusHandle,
    cancel: FocusHandle,
}

impl EventEmitter<CommunityAnswer> for CommunityWarning {}

impl CommunityWarning {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            is_understood: false,
            container: cx.focus_handle(),
            understood: cx.focus_handle(),
            enable: cx.focus_handle(),
            cancel: cx.focus_handle(),
        }
    }

    fn enable(&self, cx: &mut Context<Self>) {
        if self.is_understood {
            cx.emit(CommunityAnswer::Enable);
        }
    }
}

impl Focusable for CommunityWarning {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.understood.clone()
    }
}

impl Render for CommunityWarning {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let understood = div()
            .id("understood")
            .debug_selector(|| UNDERSTOOD.into())
            .role(Role::CheckBox)
            .aria_label(UNDERSTOOD)
            .aria_toggled(Toggled::from(self.is_understood))
            .track_focus(&self.understood.clone().tab_stop(true))
            .p(space(8.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.accent))
            .child(tick_mark(self.is_understood, cx))
            .child(UNDERSTOOD)
            .on_click(cx.listener(|warning, _, _, cx| {
                warning.is_understood = !warning.is_understood;
                cx.notify();
            }));
        let cancel = button("cancel", "Cancel", &self.cancel, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(CommunityAnswer::Cancel)));
        let enable = button("enable", "Enable", &self.enable, cx)
            .track_focus(&self.enable.clone().tab_stop(self.is_understood))
            .when(!self.is_understood, |button| {
                button.opacity(DISABLED_OPACITY)
            })
            .on_click(cx.listener(|warning, _, _, cx| warning.enable(cx)))
            .a11y_disabled(!self.is_understood);
        frame(WIDTH, cx)
            .debug_selector(|| "community-warning".into())
            .role(Role::AlertDialog)
            .aria_label(format!("{TITLE} {WARNING}"))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(CommunityAnswer::Cancel)))
            .child(heading(TITLE))
            .child(WARNING)
            .child(understood)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(space(8.0))
                    .children([cancel.into_any_element(), enable.into_any_element()]),
            )
            .focus_trap("community-warning", &self.container)
    }
}
