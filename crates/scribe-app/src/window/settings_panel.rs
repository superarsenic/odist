use super::commands::WindowCommand;
use super::main_window::MainWindow;
use super::menu_bar::MenuPlace;
use super::page_form::PageForm;
use super::toolbar::{BELOW_A_TOOL, frame, icon};
use crate::editor::Covered;
use crate::theme::Theme;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    KeyBinding, MouseButton, ParentElement, Role, ScrollHandle, StatefulInteractiveElement, Styled,
    Window, actions, div, px,
};
use gpui_component::scroll::ScrollableElement;

actions!(settings_panel, [Close]);

const CONTEXT: &str = "ScribeSettings";
const RAIL: f32 = 40.0;
const WIDTH: f32 = 340.0 + RAIL;
const BUTTON: f32 = 30.0;
const ICON: f32 = 18.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Close, Some(CONTEXT))]);
}

pub struct SettingsPanel {
    page: Entity<PageForm>,
    scroll: ScrollHandle,
}

impl MainWindow {
    pub(super) fn switch_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.settings.take() {
            panel.page.update(cx, |page, cx| page.accept_typed(cx));
            self.settle_focus(window, cx);
        } else {
            let project = self.project().clone();
            let page = cx.new(|cx| PageForm::new(project, window, cx));
            page.update(cx, |page, cx| page.focus(window, cx));
            self.settings = Some(SettingsPanel {
                page,
                scroll: ScrollHandle::new(),
            });
        }
        self.cover_view(window, cx);
        cx.notify();
    }

    pub(super) fn cover_view(&self, window: &mut Window, cx: &mut Context<Self>) {
        let covered = Covered {
            left: 0.0,
            right: if self.settings.is_some() { WIDTH } else { 0.0 },
        };
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.cover(covered, window, cx));
        }
    }

    pub(super) fn settings_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.settings.as_ref()?;
        if self.is_start_shown(cx) {
            return None;
        }
        let theme = Theme::of(cx);
        let close = cx.listener(|main, _, window, cx| {
            main.run_in_window(WindowCommand::SwitchSettings, window, cx);
        });
        let more_hint = "More for these settings";
        let popup = self.menu_popup(MenuPlace::PageSettings, BELOW_A_TOOL);
        let more = frame(
            "settingsMore",
            more_hint.into(),
            more_hint.into(),
            true,
            popup.is_some(),
            cx,
        )
        .aria_expanded(popup.is_some())
        .w(px(BUTTON))
        .child(icon("more", ICON, theme.text))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|main, _, window, cx| {
                main.switch_menu(MenuPlace::PageSettings, window, cx);
            }),
        )
        .children(popup);
        let heading = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Page"),
            )
            .child(more);
        let form = div()
            .id("settings-form")
            .debug_selector(|| "settings-form".into())
            .flex_1()
            .min_h_0()
            .track_scroll(&panel.scroll)
            .overflow_y_scroll()
            .pr(px(14.0))
            .child(panel.page.clone());
        let form = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(form)
            .vertical_scrollbar(&panel.scroll);
        let hint = "Page: hide this panel  (Esc)";
        let tab = frame("settingsPage", "Page".into(), hint.into(), true, true, cx)
            .w(px(BUTTON))
            .child(icon("page", ICON, theme.accent))
            .on_click(close);
        let rail = div()
            .flex_none()
            .w(px(RAIL))
            .h_full()
            .pt(px(10.0))
            .flex()
            .flex_col()
            .items_center()
            .border_l_1()
            .border_color(theme.border)
            .child(tab);
        let shown = div()
            .id("settings")
            .debug_selector(|| "settings".into())
            .role(Role::Group)
            .aria_label("Settings")
            .key_context(CONTEXT)
            .on_action(cx.listener(|main, _: &Close, window, cx| {
                main.run_in_window(WindowCommand::SwitchSettings, window, cx);
            }))
            .occlude()
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .w(px(WIDTH))
            .flex()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(px(14.0))
                    .py(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(heading.pr(px(14.0)))
                    .child(form),
            )
            .child(rail);
        Some(shown.into_any_element())
    }
}
