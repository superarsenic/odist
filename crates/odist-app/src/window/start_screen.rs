use super::button::{button, tick_mark};
use super::dialogs::{error_text, field};
use super::menu_bar::below;
use super::toolbar::icon;
use crate::files::title;
use crate::theme::{Theme, font_size, small_font_size};
use crate::theme::{px, row_height, space};
use gpui::{
    App, AppContext, ClickEvent, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, KeyBinding, MouseButton, ParentElement, Render,
    Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription, Toggled,
    Window, actions, div, prelude::FluentBuilder, svg, transparent_black,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use std::path::{Path, PathBuf};

actions!(start_screen, [Next, Previous, Forget, Dismiss]);

const CONTEXT: &str = "StartScreen";
const LIST_CONTEXT: &str = "RecentProjects";
const WIDTH: f32 = 600.0;
const ROW_HEIGHT: f32 = 46.0;
const MOST_ROWS: f32 = 7.0;
const FORGET_BUTTON: f32 = 26.0;
const FORGET_ICON: f32 = 14.0;
const ROW_GROUP: &str = "recent-row";
const FORGET: &str = "Remove from the list";
const WORDMARK_WIDTH: f32 = 140.0;
const WORDMARK_SHAPE: f32 = 0.3;
const AT_START: &str = "Show this when Odist starts";
const USE_VIM: &str = "Use Vim mode";
const IMPORT: &str = "Import…";
const IMPORT_MENU_WIDTH: f32 = 280.0;
const ARROW: f32 = 14.0;
const BELOW_THE_BUTTON: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Files,
    Vault,
}

impl Source {
    const ALL: [Self; 2] = [Self::Files, Self::Vault];

    const fn label(self) -> &'static str {
        match self {
            Self::Files => "Word, LibreOffice, Markdown, JSON…",
            Self::Vault => "Obsidian vault…",
        }
    }
}

struct ImportMenu {
    popup: Entity<PopupMenu>,
    chosen: Option<Source>,
    _dismissal: Subscription,
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("down", Next, Some(LIST_CONTEXT)),
        KeyBinding::new("up", Previous, Some(LIST_CONTEXT)),
        KeyBinding::new("delete", Forget, Some(LIST_CONTEXT)),
        KeyBinding::new("backspace", Forget, Some(LIST_CONTEXT)),
    ]);
}

pub enum StartEvent {
    Open(PathBuf),
    Forget(PathBuf),
    Create(String),
    ChooseProject,
    Import(String),
    ImportVault(String),
    OpenSample,
    ShowAtStart(bool),
    UseVim,
    Dismissed,
}

pub struct StartScreen {
    recent: Vec<(PathBuf, FocusHandle)>,
    is_shown_at_start: bool,
    uses_vim: bool,
    name: Entity<InputState>,
    error: Option<SharedString>,
    buttons: [FocusHandle; 4],
    import_menu: Option<ImportMenu>,
    at_start: FocusHandle,
    vim: FocusHandle,
    _keys: Subscription,
}

impl EventEmitter<StartEvent> for StartScreen {}

impl StartScreen {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name of a new project"));
        let keys = cx.subscribe(&name, |screen, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => screen.create(cx),
            InputEvent::Change if screen.error.take().is_some() => cx.notify(),
            _ => {}
        });
        Self {
            recent: Vec::new(),
            is_shown_at_start: true,
            uses_vim: false,
            name,
            error: None,
            buttons: [(); 4].map(|()| cx.focus_handle()),
            import_menu: None,
            at_start: cx.focus_handle(),
            vim: cx.focus_handle(),
            _keys: keys,
        }
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.import_menu = None;
        self.name
            .update(cx, |name, cx| name.set_value("", window, cx));
    }

    pub fn show(
        &mut self,
        recent: &[PathBuf],
        is_shown_at_start: bool,
        uses_vim: bool,
        cx: &mut Context<Self>,
    ) {
        let known = |folder: &Path| {
            let mut rows = self.recent.iter();
            let row = rows.find(|(known, _)| known == folder);
            row.map(|(_, focus)| focus.clone())
        };
        let rows = recent
            .iter()
            .map(|folder| {
                let focus = known(folder).unwrap_or_else(|| cx.focus_handle());
                (folder.clone(), focus)
            })
            .collect();
        self.recent = rows;
        self.is_shown_at_start = is_shown_at_start;
        self.uses_vim = uses_vim;
        cx.notify();
    }

    pub fn focus_name(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.name.focus_handle(cx);
        window.focus(&focus, cx);
    }

    pub fn is_name_empty(&self, cx: &App) -> bool {
        self.name.read(cx).value().is_empty()
    }

    pub fn refuse(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().to_string();
        cx.emit(StartEvent::Create(name));
    }

    fn import(&mut self, source: Source, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().to_string();
        cx.emit(match source {
            Source::Files => StartEvent::Import(name),
            Source::Vault => StartEvent::ImportVault(name),
        });
    }

    fn switch_import_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.import_menu.is_some() {
            self.close_import_menu(window, cx);
            return;
        }
        let screen = cx.weak_entity();
        let popup = PopupMenu::build(window, cx, |popup, _, _| {
            let popup = popup
                .accessibility_label(IMPORT)
                .min_w(px(IMPORT_MENU_WIDTH));
            Source::ALL.into_iter().fold(popup, |popup, source| {
                let screen = screen.clone();
                let label = source.label();
                let shown = move |_: &mut Window, _: &mut App| {
                    div()
                        .id(label)
                        .debug_selector(move || label.into())
                        .flex_1()
                        .child(label)
                };
                let row = PopupMenuItem::element(shown)
                    .accessibility_label(label)
                    .on_click(move |_, _, cx| {
                        let _ = screen.update(cx, |screen, _| {
                            if let Some(menu) = &mut screen.import_menu {
                                menu.chosen = Some(source);
                            }
                        });
                    });
                popup.item(row)
            })
        });
        let dismissal =
            cx.subscribe_in(&popup, window, |screen, _, _: &DismissEvent, window, cx| {
                screen.close_import_menu(window, cx);
            });
        let focus = popup.focus_handle(cx);
        window.focus(&focus, cx);
        self.import_menu = Some(ImportMenu {
            popup,
            chosen: None,
            _dismissal: dismissal,
        });
        cx.notify();
    }

    fn close_import_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.import_menu.take() else {
            return;
        };
        if menu.popup.focus_handle(cx).is_focused(window) {
            let [_, _, import, _] = &self.buttons;
            window.focus(import, cx);
        }
        if let Some(source) = menu.chosen {
            self.import(source, cx);
        }
        cx.notify();
    }

    fn import_button(
        &self,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let menu = self.import_menu.as_ref();
        let popup = menu.map(|menu| {
            let shown = div().occlude().child(menu.popup.clone());
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .child(below(BELOW_THE_BUTTON, shown))
        });
        let button = button("import", IMPORT, focus, cx)
            .gap(space(6.0))
            .child(icon("chevron-down", ARROW, theme.muted))
            .aria_expanded(popup.is_some())
            .when(popup.is_some(), |button| button.bg(theme.pressed))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|screen, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    screen.switch_import_menu(window, cx);
                }),
            )
            .on_click(cx.listener(|screen, event: &ClickEvent, window, cx| {
                if !matches!(event, ClickEvent::Mouse(_)) {
                    screen.switch_import_menu(window, cx);
                }
            }));
        div().relative().flex_none().child(button).children(popup)
    }

    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.focused_row(window) else {
            return;
        };
        let next = if forward {
            Some(current + 1)
        } else {
            current.checked_sub(1)
        };
        if let Some((_, focus)) = next.and_then(|next| self.recent.get(next)) {
            window.focus(focus, cx);
            cx.notify();
        }
    }

    fn focused_row(&self, window: &Window) -> Option<usize> {
        let mut rows = self.recent.iter();
        rows.position(|(_, focus)| focus.is_focused(window))
    }

    fn forget(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let mut rows = self.recent.iter();
        let Some(index) = rows.position(|(known, _)| known == folder) else {
            return;
        };
        let (folder, _) = self.recent.remove(index);
        let next = self.recent.get(index).or(self.recent.last());
        let next = next.map_or_else(|| self.name.focus_handle(cx), |(_, focus)| focus.clone());
        window.focus(&next, cx);
        cx.emit(StartEvent::Forget(folder));
        cx.notify();
    }

    fn forget_button(
        index: usize,
        name: &str,
        folder: &Path,
        is_shown: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let folder = folder.to_owned();
        div()
            .id(("forget", index))
            .debug_selector(move || format!("forget-{index}"))
            .role(Role::Button)
            .aria_label(format!("{FORGET}: {name}"))
            .flex_none()
            .size(px(FORGET_BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .when(!is_shown, |button| {
                button.invisible().group_hover(ROW_GROUP, Styled::visible)
            })
            .hover(|style| style.bg(theme.pressed))
            .tooltip(|window, cx| Tooltip::new(format!("{FORGET}  (Delete)")).build(window, cx))
            .child(icon("windowClose", FORGET_ICON, theme.text))
            .on_click(cx.listener(move |screen, _, window, cx| {
                cx.stop_propagation();
                screen.forget(&folder, window, cx);
            }))
            .a11y_disabled(false)
    }

    fn row(
        &self,
        index: usize,
        folder: &Path,
        focus: &FocusHandle,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let name = SharedString::from(title(folder));
        let place = SharedString::from(folder.display().to_string());
        let chosen = folder.to_owned();
        let forget = Self::forget_button(index, &name, folder, focus.is_focused(window), cx);
        div()
            .id(("recent", index))
            .debug_selector(move || format!("recent-{index}"))
            .role(Role::ListItem)
            .aria_label(name.clone())
            .aria_description(place.clone())
            .track_focus(&focus.clone().tab_stop(true))
            .h(px(row_height(ROW_HEIGHT)))
            .flex_none()
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(space(8.0))
            .group(ROW_GROUP)
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.accent).bg(theme.hover))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .truncate()
                            .text_size(small_font_size())
                            .text_color(theme.muted)
                            .child(place),
                    ),
            )
            .child(forget)
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(StartEvent::Open(chosen.clone()));
            }))
    }

    fn recent_projects(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.recent.is_empty() {
            return None;
        }
        let theme = Theme::of(cx);
        let mut rows = Vec::new();
        for (index, (folder, focus)) in self.recent.iter().enumerate() {
            rows.push(self.row(index, folder, focus, window, cx));
        }
        let list = div()
            .id("recent-projects")
            .role(Role::List)
            .aria_label("Recent projects")
            .key_context(LIST_CONTEXT)
            .on_action(cx.listener(|screen, _: &Next, window, cx| {
                screen.step(true, window, cx);
            }))
            .on_action(cx.listener(|screen, _: &Previous, window, cx| {
                screen.step(false, window, cx);
            }))
            .on_action(cx.listener(|screen, _: &Forget, window, cx| {
                let focused = screen.focused_row(window);
                let row = focused.and_then(|index| screen.recent.get(index));
                if let Some((folder, _)) = row.cloned() {
                    screen.forget(&folder, window, cx);
                }
            }))
            .max_h(px(MOST_ROWS * row_height(ROW_HEIGHT)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows);
        Some(
            div()
                .flex()
                .flex_col()
                .gap(space(6.0))
                .min_h(px(row_height(ROW_HEIGHT)))
                .child(div().text_color(theme.muted).child("Recent projects"))
                .child(list),
        )
    }

    fn choice(name: &'static str, is_on: bool, focus: &FocusHandle, cx: &App) -> Stateful<Div> {
        let theme = Theme::of(cx);
        div()
            .id(name)
            .debug_selector(move || name.into())
            .role(Role::CheckBox)
            .aria_label(name)
            .aria_toggled(Toggled::from(is_on))
            .track_focus(&focus.clone().tab_stop(true))
            .p(px(4.0))
            .flex()
            .items_center()
            .gap(space(8.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.accent))
            .child(tick_mark(is_on, cx))
            .child(name)
    }

    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_on = self.is_shown_at_start;
        let at_start = Self::choice(AT_START, is_on, &self.at_start, cx).on_click(cx.listener(
            move |screen, _, _, cx| {
                screen.is_shown_at_start = !is_on;
                cx.emit(StartEvent::ShowAtStart(!is_on));
                cx.notify();
            },
        ));
        let vim = Self::choice(USE_VIM, self.uses_vim, &self.vim, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StartEvent::UseVim)));
        div()
            .flex()
            .flex_wrap()
            .gap(space(16.0))
            .child(at_start)
            .child(vim)
    }
}

impl Focusable for StartScreen {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.recent.first() {
            Some((_, focus)) => focus.clone(),
            None => self.name.focus_handle(cx),
        }
    }
}

impl Render for StartScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let recent = self.recent_projects(window, cx);
        let choices = self.choices(cx);
        let [create, open, import, sample] = &self.buttons;
        let input = Input::new(&self.name).aria_label("Name of a new project");
        let create = button("create", "Create project", create, cx)
            .on_click(cx.listener(|screen, _, _, cx| screen.create(cx)));
        let open = button("open", "Open project…", open, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StartEvent::ChooseProject)));
        let import = self.import_button(import, cx);
        let sample = button("sample", "Sample project", sample, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StartEvent::OpenSample)));
        let name = div()
            .id("wordmark")
            .debug_selector(|| "wordmark".into())
            .role(Role::Image)
            .aria_label("Odist")
            .child(
                svg()
                    .path("brand/wordmark.svg")
                    .w(px(WORDMARK_WIDTH))
                    .h(px(WORDMARK_WIDTH * WORDMARK_SHAPE))
                    .text_color(theme.text),
            );
        let row = || div().flex().flex_wrap().items_center().gap(space(8.0));
        let new = row()
            .child(field(&self.name, input, window, cx).debug_selector(|| "project-name".into()))
            .child(create);
        let others = row().child(open).child(import).child(sample);
        div()
            .id("start")
            .key_context(CONTEXT)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(StartEvent::Dismissed)))
            .size_full()
            .p(space(24.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.background)
            .text_size(font_size())
            .text_color(theme.text)
            .child(
                div()
                    .w(px(WIDTH))
                    .max_w_full()
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .gap(space(14.0))
                    .child(name)
                    .children(recent)
                    .child(new)
                    .children(self.error.clone().map(error_text))
                    .child(others)
                    .child(choices),
            )
    }
}
