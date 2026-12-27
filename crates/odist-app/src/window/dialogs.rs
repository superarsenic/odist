use super::button::button;
use crate::files::{Problem, Remedy, name_of};
use crate::theme::{Theme, field_height, font_size};
use crate::theme::{px, space};
use gpui::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Window, actions, black, div,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{FocusTrapElement, Sizable};
use std::path::PathBuf;

actions!(dialog, [Dismiss]);

const CONTEXT: &str = "OdistDialog";
const PROBLEM_WIDTH: f32 = 460.0;
const NAME_WIDTH: f32 = 360.0;
const SHADE: f32 = 0.35;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Dismiss, Some(CONTEXT))]);
}

pub struct ProblemDialog {
    problem: Problem,
    container: FocusHandle,
    buttons: Vec<FocusHandle>,
}

impl EventEmitter<Remedy> for ProblemDialog {}

impl ProblemDialog {
    pub fn new(problem: Problem, cx: &mut Context<Self>) -> Self {
        Self {
            container: cx.focus_handle(),
            buttons: problem.choices.iter().map(|_| cx.focus_handle()).collect(),
            problem,
        }
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        let mut remedies = self.problem.choices.iter().map(|choice| &choice.remedy);
        let harmless = remedies.find(|remedy| matches!(remedy, Remedy::None | Remedy::KeepOpen));
        cx.emit(harmless.cloned().unwrap_or(Remedy::None));
    }
}

impl Focusable for ProblemDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.buttons.first().unwrap_or(&self.container).clone()
    }
}

impl Render for ProblemDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let mut buttons = Vec::new();
        for (index, (choice, focus)) in self.problem.choices.iter().zip(&self.buttons).enumerate() {
            let remedy = choice.remedy.clone();
            let button = button(("choice", index), choice.label, focus, cx);
            buttons.push(button.on_click(cx.listener(move |_, _, _, cx| cx.emit(remedy.clone()))));
        }
        let selector = format!("problem-{}", self.problem.title);
        let lines = self.problem.text.lines();
        let text = lines.map(|line| div().child(SharedString::from(line.to_owned())));
        frame(PROBLEM_WIDTH, cx)
            .role(Role::AlertDialog)
            .aria_label(format!("{}. {}", self.problem.title, self.problem.text))
            .on_action(cx.listener(Self::dismiss))
            .child(
                div()
                    .debug_selector(move || selector)
                    .child(heading(self.problem.title.clone())),
            )
            .child(
                div()
                    .id("problem-text")
                    .debug_selector(|| "problem-text".into())
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .text_color(theme.muted)
                    .children(text),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(space(8.0))
                    .children(buttons),
            )
            .focus_trap("problem", &self.container)
    }
}

pub enum NameEvent {
    Chosen(PathBuf, String),
    Dismissed,
}

pub struct NameDialog {
    path: PathBuf,
    name: Entity<InputState>,
    error: Option<SharedString>,
    container: FocusHandle,
    buttons: [FocusHandle; 2],
    _keys: Subscription,
}

impl EventEmitter<NameEvent> for NameDialog {}

impl NameDialog {
    pub fn new(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name_of(&path)));
        name.update(cx, |name, cx| name.select_all(window, cx));
        let keys = cx.subscribe(&name, |dialog, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => dialog.choose(cx),
            InputEvent::Change if dialog.error.take().is_some() => cx.notify(),
            _ => {}
        });
        Self {
            path,
            name,
            error: None,
            container: cx.focus_handle(),
            buttons: [cx.focus_handle(), cx.focus_handle()],
            _keys: keys,
        }
    }

    pub fn refuse(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    fn choose(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().to_string();
        cx.emit(NameEvent::Chosen(self.path.clone(), name));
    }
}

impl Focusable for NameDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.focus_handle(cx)
    }
}

impl Render for NameDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = Input::new(&self.name).aria_label("Chapter name");
        let cancel = button("cancel", "Cancel", &self.buttons[0], cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(NameEvent::Dismissed)));
        let rename = button("rename", "Rename", &self.buttons[1], cx)
            .on_click(cx.listener(|dialog, _, _, cx| dialog.choose(cx)));
        frame(NAME_WIDTH, cx)
            .role(Role::Dialog)
            .aria_label("Name of the chapter")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(NameEvent::Dismissed)))
            .child(heading("Name of the chapter"))
            .child(div().flex().child(field(&self.name, input, window, cx)))
            .children(self.error.clone().map(error_text))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(space(8.0))
                    .child(cancel)
                    .child(rename),
            )
            .focus_trap("name", &self.container)
    }
}

pub fn field(state: &Entity<InputState>, input: Input, window: &Window, cx: &App) -> Div {
    let theme = Theme::of(cx);
    let is_focused = state.focus_handle(cx).is_focused(window);
    let edge = if is_focused {
        theme.accent
    } else {
        theme.border
    };
    div()
        .h(field_height())
        .flex_1()
        .min_w(px(160.0))
        .px(px(4.0))
        .flex()
        .items_center()
        .rounded(theme.radius)
        .border_1()
        .border_color(edge)
        .bg(theme.control)
        .child(input.appearance(false).small().text_size(font_size()))
}

pub fn error_text(error: SharedString) -> impl IntoElement {
    div()
        .id("error")
        .debug_selector(|| "error".into())
        .role(Role::Alert)
        .aria_label(error.clone())
        .child(error)
}

pub fn shaded(dialog: impl IntoElement) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(black().opacity(SHADE))
        .flex()
        .items_center()
        .justify_center()
        .child(dialog)
}

pub fn frame(width: f32, cx: &App) -> Stateful<Div> {
    styled_frame(width, cx)
        .p(space(18.0))
        .flex()
        .flex_col()
        .gap(space(12.0))
}

pub fn styled_frame(width: f32, cx: &App) -> Stateful<Div> {
    let theme = Theme::of(cx);
    div()
        .id("dialog")
        .key_context(CONTEXT)
        .w(px(width))
        .max_w_full()
        .rounded(theme.popup_radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popup)
        .text_size(font_size())
        .text_color(theme.text)
}

pub fn heading(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_size(px(15.0))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}
