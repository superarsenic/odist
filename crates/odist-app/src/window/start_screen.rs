use super::button::{button, tick_mark};
use super::dialogs::{error_text, field};
use crate::files::title;
use crate::theme::{Theme, font_size, small_font_size};
use crate::theme::{px, row_height, space};
use gpui::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Toggled, Window, actions, div,
    transparent_black,
};
use gpui_component::input::{Input, InputEvent, InputState};
use std::path::{Path, PathBuf};

actions!(start_screen, [Next, Previous, Dismiss]);

const CONTEXT: &str = "StartScreen";
const LIST_CONTEXT: &str = "RecentProjects";
const WIDTH: f32 = 600.0;
const ROW_HEIGHT: f32 = 46.0;
const MOST_ROWS: f32 = 7.0;
const AT_START: &str = "Show this when Odist starts";
const USE_VIM: &str = "Use Vim mode";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("down", Next, Some(LIST_CONTEXT)),
        KeyBinding::new("up", Previous, Some(LIST_CONTEXT)),
    ]);
}

pub enum StartEvent {
    Open(PathBuf),
    Create(String),
    ChooseProject,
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
    buttons: [FocusHandle; 3],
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
            buttons: [(); 3].map(|()| cx.focus_handle()),
            at_start: cx.focus_handle(),
            vim: cx.focus_handle(),
            _keys: keys,
        }
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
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

    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut rows = self.recent.iter().map(|(_, focus)| focus);
        let Some(current) = rows.position(|focus| focus.is_focused(window)) else {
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

    fn row(
        &self,
        index: usize,
        folder: &Path,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let name = SharedString::from(title(folder));
        let place = SharedString::from(folder.display().to_string());
        let chosen = folder.to_owned();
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
            .flex_col()
            .justify_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .hover(|style| style.bg(theme.hover))
            .focus(|style| style.border_color(theme.accent).bg(theme.hover))
            .child(div().truncate().child(name))
            .child(
                div()
                    .truncate()
                    .text_size(small_font_size())
                    .text_color(theme.muted)
                    .child(place),
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(StartEvent::Open(chosen.clone()));
            }))
    }

    fn recent_projects(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.recent.is_empty() {
            return None;
        }
        let theme = Theme::of(cx);
        let mut rows = Vec::new();
        for (index, (folder, focus)) in self.recent.iter().enumerate() {
            rows.push(self.row(index, folder, focus, cx));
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
        let recent = self.recent_projects(cx);
        let choices = self.choices(cx);
        let [create, open, sample] = &self.buttons;
        let input = Input::new(&self.name).aria_label("Name of a new project");
        let create = button("create", "Create project", create, cx)
            .on_click(cx.listener(|screen, _, _, cx| screen.create(cx)));
        let open = button("open", "Open project…", open, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StartEvent::ChooseProject)));
        let sample = button("sample", "Sample project", sample, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StartEvent::OpenSample)));
        let name = div()
            .text_size(px(30.0))
            .font_weight(FontWeight::BOLD)
            .child("Odist");
        let actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space(8.0))
            .child(field(&self.name, input, window, cx).debug_selector(|| "project-name".into()))
            .child(create)
            .child(open)
            .child(sample);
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
                    .child(actions)
                    .children(self.error.clone().map(error_text))
                    .child(choices),
            )
    }
}
