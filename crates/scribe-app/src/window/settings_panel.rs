use super::commands::WindowCommand;
use super::main_window::MainWindow;
use super::menu_bar::MenuPlace;
use super::page_form::PageForm;
use super::text_form::{AllStylesWanted, TextForm};
use super::toolbar::{BELOW_A_TOOL, frame, icon};
use crate::editor::Covered;
use crate::theme::Theme;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyBinding, KeyDownEvent, MouseButton, ParentElement, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, div, px,
};
use gpui_component::scroll::ScrollableElement;
use scribe_commands::SettingsTab;
use scribe_workspace::Switch;

actions!(settings_panel, [Leave]);

const CONTEXT: &str = "ScribeSettings";
const RAIL: f32 = 40.0;
pub const WIDTH: f32 = 340.0 + RAIL;
const BUTTON: f32 = 30.0;
const ICON: f32 = 18.0;
const TABS: [SettingsTab; 2] = [SettingsTab::Page, SettingsTab::Text];

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Leave, Some(CONTEXT))]);
}

const fn label_of(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::Page => "Page",
        SettingsTab::Text => "Text",
        SettingsTab::Table => "Table",
    }
}

const fn icon_of(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::Page => "page",
        SettingsTab::Text => "text",
        SettingsTab::Table => "table",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tabs {
    shown: SettingsTab,
    own: SettingsTab,
    followed: Option<SettingsTab>,
}

impl Tabs {
    const fn new() -> Self {
        Self {
            shown: SettingsTab::Page,
            own: SettingsTab::Page,
            followed: None,
        }
    }

    fn follow(&mut self, wanted: Option<SettingsTab>) {
        if wanted == self.followed {
            return;
        }
        if self.followed.is_none() {
            self.own = self.shown;
        }
        match wanted {
            Some(wanted) => self.shown = wanted,
            None if Some(self.shown) == self.followed => self.shown = self.own,
            None => {}
        }
        self.followed = wanted;
    }
}

pub struct SettingsPanel {
    tabs: Tabs,
    page: Entity<PageForm>,
    text: Entity<TextForm>,
    rail: [FocusHandle; 2],
    scroll: ScrollHandle,
    _all_styles: Subscription,
}

impl SettingsPanel {
    fn focus_first_field(&self, window: &mut Window, cx: &mut App) {
        match self.tabs.shown {
            SettingsTab::Page => self.page.update(cx, |page, cx| page.focus(window, cx)),
            _ => self.text.update(cx, |text, cx| text.focus(window, cx)),
        }
    }
}

impl MainWindow {
    pub(super) fn switch_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            self.accept_typed_settings(window, cx);
            self.settings = None;
            self.settle_focus(window, cx);
        } else {
            let project = self.project().clone();
            let page = cx.new(|cx| PageForm::new(project.clone(), window, cx));
            let text = cx.new(|cx| TextForm::new(project, window, cx));
            let all_styles =
                cx.subscribe_in(&text, window, |main, _, _: &AllStylesWanted, window, cx| {
                    main.show_styles(window, cx);
                });
            self.settings = Some(SettingsPanel {
                _all_styles: all_styles,
                tabs: Tabs::new(),
                page,
                text,
                rail: [(); 2].map(|()| cx.focus_handle().tab_stop(true)),
                scroll: ScrollHandle::new(),
            });
            self.settings_follow_text(window, cx);
            if let Some(panel) = &self.settings {
                panel.focus_first_field(window, cx);
            }
        }
        self.cover_view(window, cx);
        cx.notify();
    }

    pub(super) fn accept_typed_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &self.settings {
            panel.page.update(cx, |page, cx| page.accept_typed(cx));
            let accept = |text: &mut TextForm, cx: &mut Context<TextForm>| {
                text.accept_typed(window, cx);
            };
            panel.text.update(cx, accept);
        }
    }

    pub(super) fn settings_follow_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.view(cx);
        let follows = self.is_shown(Switch::PanelFollowsCursor, cx);
        let Some(panel) = &mut self.settings else {
            return;
        };
        let shown = panel.tabs.shown;
        if !follows {
            panel.tabs.followed = None;
        } else if let Some(view) = view.as_ref().map(|view| view.read(cx))
            && !view.is_selecting()
        {
            let has_selection = !view.page().selection().is_empty();
            panel
                .tabs
                .follow(has_selection.then_some(SettingsTab::Text));
        }
        let is_other = shown != panel.tabs.shown;
        panel
            .text
            .update(cx, |text, cx| text.follow(view, window, cx));
        if is_other {
            cx.notify();
        }
    }

    pub(super) fn settings_tab(&self) -> SettingsTab {
        let panel = self.settings.as_ref();
        panel.map_or(SettingsTab::Page, |panel| panel.tabs.shown)
    }

    fn press_tab(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_tab() == tab {
            self.run_in_window(WindowCommand::SwitchSettings, window, cx);
            return;
        }
        self.accept_typed_settings(window, cx);
        if let Some(panel) = &mut self.settings {
            panel.tabs.shown = tab;
            panel.scroll.set_offset(gpui::Point::default());
        }
        cx.notify();
    }

    fn leave_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_tab() == SettingsTab::Page {
            self.run_in_window(WindowCommand::SwitchSettings, window, cx);
        } else {
            self.accept_typed_settings(window, cx);
            self.settle_focus(window, cx);
        }
    }

    pub(super) fn cover_view(&self, window: &mut Window, cx: &mut Context<Self>) {
        let covered = Covered {
            left: self.side_width(window),
            right: if self.settings.is_some() { WIDTH } else { 0.0 },
        };
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.cover(covered, window, cx));
        }
    }

    pub(super) fn side_width(&self, window: &Window) -> f32 {
        let settings = self.settings.as_ref().map(|_| WIDTH);
        let room = f32::from(window.viewport_size().width);
        self.side.width(room, settings, WIDTH)
    }

    fn more_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let hint = "More for these settings";
        let place = MenuPlace::Settings(self.settings_tab());
        let popup = self.menu_popup(place, BELOW_A_TOOL);
        let is_open = popup.is_some();
        frame(
            "settingsMore",
            hint.into(),
            (!is_open).then(|| hint.into()),
            true,
            is_open,
            cx,
        )
        .aria_expanded(is_open)
        .tab_index(0)
        .w(px(BUTTON))
        .child(icon("more", ICON, Theme::of(cx).text))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |main, _, window, cx| main.switch_menu(place, window, cx)),
        )
        .on_key_down(cx.listener(move |main, event: &KeyDownEvent, window, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space" | "down") {
                cx.stop_propagation();
                main.switch_menu(place, window, cx);
            }
        }))
        .children(popup)
        .into_any_element()
    }

    fn rail(&self, panel: &SettingsPanel, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let mut buttons = Vec::new();
        for (index, tab) in TABS.into_iter().enumerate() {
            let is_shown = tab == panel.tabs.shown;
            let label = label_of(tab);
            let hint = match (is_shown, tab) {
                (true, SettingsTab::Page) => format!("{label}: hide this panel  (Esc)"),
                (true, _) => format!("{label}: hide this panel"),
                (false, _) => label.to_owned(),
            };
            let id = match tab {
                SettingsTab::Page => "settingsPage",
                SettingsTab::Text => "settingsText",
                SettingsTab::Table => "settingsTable",
            };
            let color = if is_shown { theme.accent } else { theme.text };
            let button = frame(id, label.into(), Some(hint), true, is_shown, cx)
                .role(Role::Tab)
                .aria_selected(is_shown)
                .track_focus(&panel.rail[index])
                .border_1()
                .border_color(theme.border.opacity(0.0))
                .focus(|style| style.border_color(theme.accent))
                .w(px(BUTTON))
                .child(icon(icon_of(tab), ICON, color))
                .on_click(cx.listener(move |main, _, window, cx| main.press_tab(tab, window, cx)));
            buttons.push(button);
        }
        let handles = panel.rail.clone();
        div()
            .id("settings-rail")
            .role(Role::TabList)
            .flex_none()
            .w(px(RAIL))
            .h_full()
            .pt(px(10.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .border_l_1()
            .border_color(theme.border)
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
            .children(buttons)
            .into_any_element()
    }

    pub(super) fn settings_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.settings.as_ref()?;
        if self.is_start_shown(cx) {
            return None;
        }
        let theme = Theme::of(cx);
        let label = label_of(panel.tabs.shown);
        let title = div()
            .debug_selector(move || format!("settings-heading-{label}"))
            .text_size(px(15.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(label);
        let heading = div()
            .flex()
            .items_center()
            .justify_between()
            .pr(px(14.0))
            .child(title)
            .child(self.more_settings(cx));
        let content = match panel.tabs.shown {
            SettingsTab::Page => panel.page.clone().into_any_element(),
            _ => panel.text.clone().into_any_element(),
        };
        let form = div()
            .id("settings-form")
            .debug_selector(|| "settings-form".into())
            .flex_1()
            .min_h_0()
            .track_scroll(&panel.scroll)
            .overflow_y_scroll()
            .pr(px(14.0))
            .child(content);
        let form = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(form)
            .vertical_scrollbar(&panel.scroll);
        let body = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .pl(px(14.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(heading)
            .child(form);
        let shown = div()
            .id("settings")
            .debug_selector(|| "settings".into())
            .role(Role::Group)
            .aria_label("Settings")
            .key_context(CONTEXT)
            .on_action(cx.listener(|main, _: &Leave, window, cx| main.leave_settings(window, cx)))
            .on_mouse_down_out(cx.listener(|main, _, window, cx| {
                main.accept_typed_settings(window, cx);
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
            .child(body)
            .child(self.rail(panel, cx));
        Some(shown.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_followed_tab_gives_way_to_the_one_shown_before() {
        let mut tabs = Tabs::new();
        tabs.follow(Some(SettingsTab::Text));
        assert_eq!(tabs.shown, SettingsTab::Text);
        tabs.follow(None);
        assert_eq!(tabs.shown, SettingsTab::Page);

        tabs.shown = SettingsTab::Text;
        tabs.follow(Some(SettingsTab::Text));
        tabs.follow(None);
        assert_eq!(tabs.shown, SettingsTab::Text);

        tabs.follow(Some(SettingsTab::Text));
        tabs.shown = SettingsTab::Page;
        tabs.follow(None);
        assert_eq!(tabs.shown, SettingsTab::Page);
    }
}
