use super::commands::{TablePlace, WindowCommand};
use super::main_window::MainWindow;
use super::menu_bar::MenuPlace;
use super::page_form::PageForm;
use super::table_form::{TableCommandAsked, TableForm};
use super::text_form::{StylesWanted, TextForm};
use super::toolbar::{BELOW_A_TOOL, frame, icon};
use crate::editor::{Covered, Page};
use crate::keys::CommandHost;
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
const TABS: [SettingsTab; 3] = [SettingsTab::Page, SettingsTab::Text, SettingsTab::Table];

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

fn tab_for(page: &Page) -> Option<SettingsTab> {
    let has_selected_text = !page.selection().is_empty() && !page.has_selected_cells();
    if has_selected_text {
        Some(SettingsTab::Text)
    } else {
        page.is_in_table().then_some(SettingsTab::Table)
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
    table: Entity<TableForm>,
    rail: [FocusHandle; TABS.len()],
    scroll: ScrollHandle,
    _wishes: [Subscription; 2],
}

#[derive(Default)]
pub struct SettingsInTable {
    was_wanted: bool,
    opened_itself: bool,
}

impl SettingsPanel {
    fn focus_first_field(&self, window: &mut Window, cx: &mut App) {
        match self.tabs.shown {
            SettingsTab::Page => self.page.update(cx, |page, cx| page.focus(window, cx)),
            SettingsTab::Text => self.text.update(cx, |text, cx| text.focus(window, cx)),
            SettingsTab::Table => self.table.update(cx, |table, cx| {
                table.focus(TablePlace::Size, window, cx);
            }),
        }
    }
}

impl MainWindow {
    pub(super) fn switch_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            self.close_settings(window, cx);
            return;
        }
        self.open_settings(window, cx);
        if let Some(panel) = &self.settings {
            panel.focus_first_field(window, cx);
        }
    }

    pub(super) fn show_settings(
        &mut self,
        is_wanted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (&self.settings, is_wanted) {
            (None, true) => self.open_settings(window, cx),
            (Some(_), false) => self.close_settings(window, cx),
            _ => {}
        }
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project().clone();
        let page = cx.new(|cx| PageForm::new(project.clone(), window, cx));
        let text = cx.new(|cx| TextForm::new(project.clone(), window, cx));
        let scroll = ScrollHandle::new();
        let table = cx.new(|cx| TableForm::new(project, scroll.clone(), window, cx));
        let wishes = [
            cx.subscribe_in(
                &text,
                window,
                |main, _, wanted: &StylesWanted, window, cx| match wanted {
                    StylesWanted::All => main.show_styles_at_caret(window, cx),
                    StylesWanted::OfBoxes => main.show_box_styles(window, cx),
                },
            ),
            cx.subscribe_in(
                &table,
                window,
                |main, _, asked: &TableCommandAsked, window, cx| {
                    main.run_command(asked.0, window, cx);
                },
            ),
        ];
        self.settings_in_table.opened_itself = false;
        self.settings = Some(SettingsPanel {
            _wishes: wishes,
            tabs: Tabs::new(),
            page,
            text,
            table,
            rail: [(); TABS.len()].map(|()| cx.focus_handle().tab_stop(true)),
            scroll,
        });
        self.settings_follow_text(window, cx);
        self.cover_view(window, cx);
        cx.notify();
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_typed_settings(window, cx);
        self.settings_in_table.opened_itself = false;
        self.settings = None;
        self.settle_focus(window, cx);
        self.cover_view(window, cx);
        cx.notify();
    }

    pub(super) fn shows_table_settings(&self) -> bool {
        self.settings.is_some() && self.settings_tab() == SettingsTab::Table
    }

    pub(super) fn show_table_settings(
        &mut self,
        place: TablePlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if place == TablePlace::Size && self.shows_table_settings() {
            self.close_settings(window, cx);
            return;
        }
        if self.settings.is_none() {
            self.open_settings(window, cx);
        }
        self.show_tab(SettingsTab::Table, window, cx);
        if let Some(panel) = &self.settings {
            panel
                .table
                .update(cx, |table, cx| table.focus(place, window, cx));
        }
    }

    fn open_settings_in_tables(
        &mut self,
        is_in_table: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self.project().read(cx).settings();
        let is_automatic = !self.is_quiet()
            && settings.is_some_and(|settings| settings.is_on(Switch::TableSettingsInTables));
        let is_wanted = is_automatic && is_in_table;
        let was_wanted = std::mem::replace(&mut self.settings_in_table.was_wanted, is_wanted);
        if is_wanted && !was_wanted && self.settings.is_none() {
            self.open_settings(window, cx);
            self.settings_in_table.opened_itself = true;
        } else if was_wanted && !is_wanted && self.settings_in_table.opened_itself {
            self.close_settings(window, cx);
        }
    }

    pub(super) fn accept_typed_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &self.settings {
            panel.page.update(cx, |page, cx| page.accept_typed(cx));
            let accept = |text: &mut TextForm, cx: &mut Context<TextForm>| {
                text.accept_typed(window, cx);
            };
            panel.text.update(cx, accept);
            panel
                .table
                .update(cx, |table, cx| table.accept_typed(window, cx));
        }
    }

    pub(super) fn settings_follow_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.view(cx);
        let still = view.as_ref().map(|view| view.read(cx));
        let still = still.filter(|view| !view.is_selecting());
        let is_settled = still.is_some() || view.is_none();
        let wanted = still.and_then(|view| tab_for(view.page()));
        if is_settled {
            let is_in_table = still.is_some_and(|view| view.page().is_in_table());
            self.open_settings_in_tables(is_in_table, window, cx);
        }
        let follows = self.is_shown(Switch::PanelFollowsCursor, cx);
        let Some(panel) = &mut self.settings else {
            return;
        };
        let shown = panel.tabs.shown;
        if !follows {
            panel.tabs.followed = None;
        } else if is_settled && view.is_some() {
            panel.tabs.follow(wanted);
        }
        let is_other = shown != panel.tabs.shown;
        panel.text.update(cx, |text, cx| {
            text.follow(view.clone(), window, cx);
        });
        panel
            .table
            .update(cx, |table, cx| table.follow(view, window, cx));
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
        self.show_tab(tab, window, cx);
    }

    fn show_tab(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_tab() == tab {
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
        let covered = if self.is_divided(cx) {
            Covered::default()
        } else {
            Covered {
                left: self.side_width(window),
                right: if self.settings.is_some() { WIDTH } else { 0.0 },
            }
        };
        for view in self.views_on_screen() {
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
            SettingsTab::Text => panel.text.clone().into_any_element(),
            SettingsTab::Table => panel.table.clone().into_any_element(),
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
