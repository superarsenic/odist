use super::box_tab::BoxTab;
use super::commands::{TablePlace, WindowCommand};
use super::contents_tab::ContentsTab;
use super::extension_tab::ExtensionTab;
use super::image_tab::ImageTab;
use super::main_window::MainWindow;
use super::menu_bar::MenuPlace;
use super::overview::{BlockWanted, Listed, Overview};
use super::page_form::PageForm;
use super::panel_actions::CommandAsked;
use super::table_form::TableForm;
use super::tags_tab::TagsTab;
use super::text_form::{StylesWanted, TextForm};
use super::toolbar::{BELOW_A_TOOL, frame, icon};
use crate::editor::{Covered, Page};
use crate::keys::CommandHost;
use crate::theme::Theme;
use crate::theme::{on_screen, px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyBinding, KeyDownEvent, MouseButton, ParentElement, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, actions, div,
};
use gpui_component::scroll::ScrollableElement;
use odist_commands::{Condition, SettingsTab};
use odist_workspace::{SidePanel, Switch};

actions!(settings_panel, [Leave]);

const CONTEXT: &str = "OdistSettings";
const RAIL: f32 = 40.0;
const BUTTON: f32 = 30.0;
const ICON: f32 = 18.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Leave, Some(CONTEXT))]);
}

const fn label_of(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::Extension(_) => "Extension",
        SettingsTab::Page => "Page",
        SettingsTab::Text => "Text",
        SettingsTab::Table => "Table",
        SettingsTab::Image => "Image",
        SettingsTab::Box => "Box",
        SettingsTab::Contents => "Contents",
        SettingsTab::Comments => "Comments",
        SettingsTab::Revisions => "Revisions",
        SettingsTab::Ttrpg => "TTRPG",
        SettingsTab::Tags => "Tags",
    }
}

const fn icon_of(tab: SettingsTab) -> Option<&'static str> {
    Some(match tab {
        SettingsTab::Page => "page",
        SettingsTab::Text => "text",
        SettingsTab::Table => "table",
        SettingsTab::Image => "image",
        SettingsTab::Box => "note",
        SettingsTab::Contents => "contents",
        SettingsTab::Comments => "comment",
        SettingsTab::Revisions => "revisions",
        SettingsTab::Ttrpg => "dice",
        SettingsTab::Tags => "tag",
        SettingsTab::Extension(_) => return None,
    })
}

fn tab_for(page: &Page) -> Option<SettingsTab> {
    if page.meets(Condition::OnImage) {
        return Some(SettingsTab::Image);
    }
    if page.meets(Condition::OnContents) {
        return Some(SettingsTab::Contents);
    }
    let has_selected_text = !page.selection().is_empty() && !page.has_selected_cells();
    if has_selected_text {
        Some(SettingsTab::Text)
    } else if page.meets(Condition::InBox) {
        Some(SettingsTab::Box)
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
            Some(_) if self.shown.is_list() => {}
            Some(wanted) => self.shown = wanted,
            None if Some(self.shown) == self.followed => self.shown = self.own,
            None => {}
        }
        self.followed = wanted;
    }

    fn keep_to(&mut self, offered: &[SettingsTab]) {
        if offered.contains(&self.shown) {
            return;
        }
        self.shown = if offered.contains(&self.own) {
            self.own
        } else {
            SettingsTab::Page
        };
    }
}

pub struct SettingsPanel {
    tabs: Tabs,
    page: Entity<PageForm>,
    text: Entity<TextForm>,
    table: Entity<TableForm>,
    image: Entity<ImageTab>,
    contents: Entity<ContentsTab>,
    boxes: Entity<BoxTab>,
    comments: Entity<Overview>,
    revisions: Entity<Overview>,
    ttrpg: Entity<Overview>,
    tags: Entity<TagsTab>,
    pub(super) extension: Entity<ExtensionTab>,
    offered: Vec<SettingsTab>,
    rail: Vec<FocusHandle>,
    form: FocusHandle,
    scroll: ScrollHandle,
    _wishes: [Subscription; 10],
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
            SettingsTab::Image => self.image.update(cx, |image, cx| image.focus(window, cx)),
            SettingsTab::Contents => self
                .contents
                .update(cx, |contents, cx| contents.focus(window, cx)),
            SettingsTab::Box => self.boxes.update(cx, |boxes, cx| boxes.focus(window, cx)),
            SettingsTab::Comments => self
                .comments
                .update(cx, |comments, cx| comments.focus(window, cx)),
            SettingsTab::Revisions => self
                .revisions
                .update(cx, |revisions, cx| revisions.focus(window, cx)),
            SettingsTab::Ttrpg => self.ttrpg.update(cx, |ttrpg, cx| ttrpg.focus(window, cx)),
            SettingsTab::Tags => self.tags.update(cx, |tags, cx| tags.focus(window, cx)),
            SettingsTab::Extension(_) => self
                .extension
                .update(cx, |extension, cx| extension.focus(window, cx)),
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
        let table = cx.new(|cx| TableForm::new(project.clone(), scroll.clone(), window, cx));
        let image = cx.new(|cx| ImageTab::new(window, cx));
        let contents = cx.new(|cx| ContentsTab::new(window, cx));
        let boxes = cx.new(|cx| BoxTab::new(project, window, cx));
        let extensions = self.extensions.clone();
        let extension = cx.new(|_| ExtensionTab::new(extensions));
        let [comments, revisions, ttrpg] = [Listed::Comments, Listed::Revisions, Listed::Blocks]
            .map(|listed| cx.new(|cx| Overview::new(listed, scroll.clone(), cx)));
        let index = self.tags.clone();
        let tags = cx.new(|cx| TagsTab::new(index, window, cx));
        let wishes = [
            cx.subscribe_in(&text, window, |main, _, _: &StylesWanted, window, cx| {
                main.show_styles_at_caret(window, cx)
            }),
            cx.subscribe_in(&table, window, Self::run_from_tab),
            cx.subscribe_in(&image, window, Self::run_from_tab),
            cx.subscribe_in(&contents, window, Self::run_from_tab),
            cx.subscribe_in(&boxes, window, Self::run_from_tab),
            cx.subscribe_in(&comments, window, Self::run_from_tab),
            cx.subscribe_in(&revisions, window, Self::run_from_tab),
            cx.subscribe_in(
                &ttrpg,
                window,
                |main, _, wanted: &BlockWanted, window, cx| {
                    main.put_extension_block(&wanted.0, window, cx);
                },
            ),
            cx.subscribe_in(&tags, window, Self::hear_tags),
            cx.subscribe_in(&extension, window, |main, _, used, window, cx| {
                main.use_widget(used, window, cx);
            }),
        ];
        self.settings_in_table.opened_itself = false;
        self.settings = Some(SettingsPanel {
            _wishes: wishes,
            tabs: Tabs::new(),
            page,
            text,
            table,
            image,
            contents,
            boxes,
            comments,
            revisions,
            ttrpg,
            tags,
            extension,
            offered: Vec::new(),
            rail: Vec::new(),
            form: cx.focus_handle(),
            scroll,
        });
        self.settings_follow_text(window, cx);
        self.cover_view(window, cx);
        cx.notify();
    }

    fn run_from_tab<T>(
        &mut self,
        _: &Entity<T>,
        asked: &CommandAsked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_command(asked.0, window, cx);
    }

    pub(super) fn offers_tab(&self, tab: SettingsTab, cx: &App) -> bool {
        let is_at = |condition| {
            self.view(cx)
                .is_some_and(|view| view.read(cx).page().meets(condition))
        };
        match tab {
            SettingsTab::Page | SettingsTab::Text | SettingsTab::Table => true,
            SettingsTab::Image => is_at(Condition::OnImage),
            SettingsTab::Box => is_at(Condition::InBox),
            SettingsTab::Contents => is_at(Condition::OnContents),
            SettingsTab::Comments => self.offers_review(cx),
            SettingsTab::Revisions => self.offers_revisions(cx),
            SettingsTab::Ttrpg => self.offers_ttrpg(cx),
            SettingsTab::Tags => self.offers_tags(cx),
            SettingsTab::Extension(serial) => {
                let tabs = self.extensions.read(cx).tabs();
                tabs.iter().any(|(known, _)| *known == serial)
            }
        }
    }

    pub(super) fn shows_settings_of(&self, tab: SettingsTab) -> bool {
        self.settings.is_some() && self.settings_tab() == tab
    }

    pub(super) fn show_settings_of(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shows_settings_of(tab) {
            self.close_settings(window, cx);
            return;
        }
        if self.settings.is_none() {
            self.open_settings(window, cx);
        }
        self.show_tab(tab, window, cx);
        if let Some(panel) = &self.settings {
            panel.focus_first_field(window, cx);
        }
    }

    pub(super) fn show_extension(
        &mut self,
        serial: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.is_none() {
            self.open_settings(window, cx);
        }
        self.show_tab(SettingsTab::Extension(serial), window, cx);
        if let Some(panel) = &self.settings {
            panel.focus_first_field(window, cx);
        }
    }

    fn tab_label(&self, tab: SettingsTab, cx: &App) -> SharedString {
        if let SettingsTab::Extension(serial) = tab {
            let mut tabs = self.extensions.read(cx).tabs().into_iter();
            let known = tabs.find(|(known, _)| *known == serial);
            if let Some((_, title)) = known {
                return title.into();
            }
        }
        label_of(tab).into()
    }

    pub(super) fn save_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_none() {
            self.open_settings(window, cx);
        }
        self.show_tab(SettingsTab::Revisions, window, cx);
        if let Some(panel) = &self.settings {
            panel
                .revisions
                .update(cx, |revisions, cx| revisions.name_a_version(window, cx));
        }
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_typed_settings(window, cx);
        self.settings_in_table.opened_itself = false;
        self.settings = None;
        self.extensions_follow(window, cx);
        self.move_comments_into_tab(cx);
        self.settle_focus(window, cx);
        self.cover_view(window, cx);
        cx.notify();
    }

    pub(super) fn shows_table_settings(&self) -> bool {
        self.shows_settings_of(SettingsTab::Table)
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
            panel
                .image
                .update(cx, |image, cx| image.accept_typed(window, cx));
            panel.contents.update(cx, |contents, cx| {
                contents.accept_typed(window, cx);
            });
            panel
                .boxes
                .update(cx, |boxes, cx| boxes.accept_typed(window, cx));
            panel
                .tags
                .update(cx, |tags, cx| tags.accept_typed(window, cx));
            for typed in panel.extension.read(cx).unaccepted(cx) {
                self.use_widget(&typed, window, cx);
            }
        }
    }

    pub(super) fn settings_follow_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.extensions_follow(window, cx);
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
        let offered = SettingsTab::ALL.into_iter();
        let offered = offered.filter(|tab| self.offers_tab(*tab, cx));
        let tabs = self.extensions.read(cx).tabs().into_iter();
        let extensions = tabs.map(|(serial, _)| SettingsTab::Extension(serial));
        let offered: Vec<_> = offered.chain(extensions).collect();
        let Some(panel) = &mut self.settings else {
            return;
        };
        let shown = panel.tabs.shown;
        if !follows {
            panel.tabs.followed = None;
        } else if is_settled && view.is_some() {
            panel.tabs.follow(wanted);
        }
        let mut has_lost_focus = false;
        if is_settled && panel.offered != offered {
            has_lost_focus = !offered.contains(&shown) && panel.form.contains_focused(window, cx);
            panel.tabs.keep_to(&offered);
            let known = panel.offered.drain(..).zip(panel.rail.drain(..));
            let known: Vec<_> = known.collect();
            let handle = |tab: &SettingsTab| {
                let known = known.iter().find(|(known, _)| known == tab);
                known.map_or_else(
                    || cx.focus_handle().tab_stop(true),
                    |(_, handle)| handle.clone(),
                )
            };
            panel.rail = offered.iter().map(handle).collect();
            panel.offered = offered;
            cx.notify();
        }
        let is_other = shown != panel.tabs.shown;
        panel.text.update(cx, |text, cx| {
            text.follow(view.clone(), window, cx);
        });
        panel
            .table
            .update(cx, |table, cx| table.follow(view.clone(), window, cx));
        panel
            .image
            .update(cx, |image, cx| image.follow(view.clone(), window, cx));
        panel.contents.update(cx, |contents, cx| {
            contents.follow(view.clone(), window, cx);
        });
        panel
            .boxes
            .update(cx, |boxes, cx| boxes.follow(view, window, cx));
        self.shown_list_follows(window, cx);
        if is_other {
            cx.notify();
        }
        if has_lost_focus {
            self.settle_focus(window, cx);
        }
    }

    fn move_comments_into_tab(&mut self, cx: &mut Context<Self>) {
        let view = self.view(cx);
        let view = view.filter(|_| self.shows_settings_of(SettingsTab::Comments));
        let wanted = view.as_ref().map(Entity::downgrade);
        if wanted != self.comments_in_tab {
            let before = std::mem::replace(&mut self.comments_in_tab, wanted);
            if let Some(before) = before.and_then(|before| before.upgrade()) {
                before.update(cx, |before, cx| before.show_comments_in_panel(false, cx));
            }
        }
        if let Some(view) = view {
            view.update(cx, |view, cx| view.show_comments_in_panel(true, cx));
        }
    }

    fn shown_list_follows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.extensions_follow(window, cx);
        self.move_comments_into_tab(cx);
        let list = self
            .settings
            .as_ref()
            .and_then(|panel| match panel.tabs.shown {
                SettingsTab::Comments => Some(&panel.comments),
                SettingsTab::Revisions => Some(&panel.revisions),
                SettingsTab::Ttrpg => Some(&panel.ttrpg),
                _ => None,
            });
        if let Some(list) = list {
            let view = self.view(cx);
            list.update(cx, |list, cx| list.follow(view, cx));
        }
        let tags = self.settings.as_ref().map(|panel| panel.tags.clone());
        if let Some(tags) = tags {
            let view = self.view(cx);
            tags.update(cx, |tags, cx| tags.follow(view, window, cx));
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
        self.shown_list_follows(window, cx);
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
                left: on_screen(self.panel_width(SidePanel::Chapters, window, cx)),
                right: on_screen(self.panel_width(SidePanel::Settings, window, cx)),
            }
        };
        for view in self.views_on_screen() {
            view.update(cx, |view, cx| view.cover(covered, window, cx));
        }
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
        let mut handles = Vec::new();
        for (tab, handle) in panel.offered.iter().copied().zip(&panel.rail) {
            handles.push(handle.clone());
            let is_shown = tab == panel.tabs.shown;
            let label = self.tab_label(tab, cx);
            let hint = match (is_shown, tab) {
                (true, SettingsTab::Page) => format!("{label}: hide this panel  (Esc)"),
                (true, _) => format!("{label}: hide this panel"),
                (false, _) => label.to_string(),
            };
            let id = match tab {
                SettingsTab::Page => "settingsPage",
                SettingsTab::Text => "settingsText",
                SettingsTab::Table => "settingsTable",
                SettingsTab::Image => "settingsImage",
                SettingsTab::Box => "settingsBox",
                SettingsTab::Contents => "settingsContents",
                SettingsTab::Comments => "settingsComments",
                SettingsTab::Revisions => "settingsRevisions",
                SettingsTab::Ttrpg => "settingsTtrpg",
                SettingsTab::Tags => "settingsTags",
                SettingsTab::Extension(_) => "settingsExtension",
            };
            let id = match tab {
                SettingsTab::Extension(_) => format!("{id}-{label}"),
                _ => id.to_owned(),
            };
            let first = label.chars().next().unwrap_or_default();
            let color = if is_shown { theme.accent } else { theme.text };
            let button = frame(id, label.to_string(), Some(hint), true, is_shown, cx)
                .role(Role::Tab)
                .aria_selected(is_shown)
                .track_focus(handle)
                .border_1()
                .border_color(theme.border.opacity(0.0))
                .focus(|style| style.border_color(theme.accent))
                .w(px(BUTTON))
                .child(match icon_of(tab) {
                    Some(name) => icon(name, ICON, color).into_any_element(),
                    None => div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(first.to_uppercase().to_string())
                        .into_any_element(),
                })
                .on_click(cx.listener(move |main, _, window, cx| main.press_tab(tab, window, cx)));
            buttons.push(button);
        }
        div()
            .id("settings-rail")
            .role(Role::TabList)
            .flex_none()
            .w(px(RAIL))
            .h_full()
            .pt(space(10.0))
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

    pub(super) fn settings_panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let panel = self.settings.as_ref()?;
        if self.is_start_shown(cx) {
            return None;
        }
        let theme = Theme::of(cx);
        let label = self.tab_label(panel.tabs.shown, cx);
        let selector = format!("settings-heading-{label}");
        let title = div()
            .debug_selector(move || selector)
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
            SettingsTab::Image => panel.image.clone().into_any_element(),
            SettingsTab::Box => panel.boxes.clone().into_any_element(),
            SettingsTab::Contents => panel.contents.clone().into_any_element(),
            SettingsTab::Comments => panel.comments.clone().into_any_element(),
            SettingsTab::Revisions => panel.revisions.clone().into_any_element(),
            SettingsTab::Ttrpg => panel.ttrpg.clone().into_any_element(),
            SettingsTab::Tags => panel.tags.clone().into_any_element(),
            SettingsTab::Extension(_) => panel.extension.clone().into_any_element(),
        };
        let form = div()
            .id("settings-form")
            .debug_selector(|| "settings-form".into())
            .track_focus(&panel.form)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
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
            .py(space(10.0))
            .flex()
            .flex_col()
            .gap(space(6.0))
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
            .w(px(self.panel_width(SidePanel::Settings, window, cx)))
            .flex()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.bar_fill())
            .child(body)
            .child(self.rail(panel, cx));
        Some(shown.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALWAYS_OFFERED: [SettingsTab; 3] =
        [SettingsTab::Page, SettingsTab::Text, SettingsTab::Table];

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

    #[test]
    fn an_open_list_stays_and_a_tab_that_is_gone_gives_way() {
        let mut tabs = Tabs::new();
        tabs.shown = SettingsTab::Comments;
        tabs.follow(Some(SettingsTab::Table));
        assert_eq!(tabs.shown, SettingsTab::Comments);
        tabs.shown = SettingsTab::Table;
        tabs.follow(None);
        assert_eq!(tabs.shown, SettingsTab::Comments);

        tabs.keep_to(&ALWAYS_OFFERED);
        assert_eq!(tabs.shown, SettingsTab::Page);
        tabs.own = SettingsTab::Text;
        tabs.shown = SettingsTab::Image;
        tabs.keep_to(&ALWAYS_OFFERED);
        assert_eq!(tabs.shown, SettingsTab::Text);
    }
}
