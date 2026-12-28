use super::button::button;
use super::fields::DISABLED_OPACITY;
use crate::files::Project;
use crate::keys::{KeyFile, Keys};
use crate::theme::{Theme, small_font_size};
use crate::theme::{px, space};
use gpui::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeystrokeEvent,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::tooltip::Tooltip;
use odist_commands::{CannotAssign, Key, KeyPress, LocalCommand, Named, Place, Shortcut};

const LEAST_WIDTH: f32 = 130.0;
const NO_SHORTCUT: &str = "None";
const WAITING_FOR_KEYS: &str = "Press the keys…";
const REMOVE: &str = "Remove the shortcut";

pub struct ShortcutField {
    project: Entity<Project>,
    explanation: &'static str,
    command: String,
    problem: Option<String>,
    recording: Option<Subscription>,
    is_saving: bool,
    recorder: FocusHandle,
    remover: FocusHandle,
    _changes: [Subscription; 2],
}

impl ShortcutField {
    pub fn new(
        project: Entity<Project>,
        explanation: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let recorder = cx.focus_handle();
        let changes = [
            cx.on_blur(&recorder, window, |field, _, cx| field.stop(cx)),
            cx.observe_global::<Keys>(|_, cx| cx.notify()),
        ];
        Self {
            project,
            explanation,
            command: String::new(),
            problem: None,
            recording: None,
            is_saving: false,
            recorder,
            remover: cx.focus_handle(),
            _changes: changes,
        }
    }

    pub fn follow(&mut self, command: String, cx: &mut Context<Self>) {
        if self.command != command {
            self.command = command;
            self.stop(cx);
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.recording = None;
        self.problem = None;
        cx.notify();
    }

    fn switch_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_recording = self.recording.is_some();
        self.stop(cx);
        if was_recording || self.is_saving {
            return;
        }
        window.focus(&self.recorder, cx);
        let field = cx.weak_entity();
        let own_window = window.window_handle();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == own_window {
                let heard = field.update(cx, |field, cx| field.hear(event, window, cx));
                if heard.is_ok() {
                    cx.stop_propagation();
                }
            }
        });
        self.recording = Some(keys);
    }

    fn hear(&mut self, event: &KeystrokeEvent, window: &Window, cx: &mut Context<Self>) {
        let Some(press) = cx.global::<Keys>().press_of(event, window) else {
            return;
        };
        if press.key == Key::Named(Named::Escape) {
            return self.stop(cx);
        }
        match self.shortcut_from(&press, cx) {
            Ok(shortcut) => {
                self.stop(cx);
                self.assign(vec![shortcut], cx);
            }
            Err(problem) => {
                self.problem = Some(problem.to_string());
                cx.notify();
            }
        }
    }

    fn shortcut_from(
        &self,
        press: &KeyPress,
        cx: &Context<Self>,
    ) -> Result<Shortcut, CannotAssign> {
        let keys = cx.global::<Keys>();
        let named = |problem| match problem {
            CannotAssign::UsedBy(id) => {
                let title = keys.title_of(&id).map(ToOwned::to_owned);
                CannotAssign::UsedBy(title.unwrap_or(id))
            }
            CannotAssign::NeedsModifier => problem,
        };
        let stroke = keys
            .keymap
            .stroke_for(&self.command, press)
            .map_err(named)?;
        match LocalCommand::pressed(Place::Text, press).next() {
            Some(user) => Err(CannotAssign::UsedBy(user.title.to_owned())),
            None => Ok(stroke.into()),
        }
    }

    fn assign(&mut self, shortcuts: Vec<Shortcut>, cx: &mut Context<Self>) {
        let file = KeyFile::in_folder(&self.project.read(cx).data_folder());
        let command = self.command.clone();
        let writing = cx.background_spawn(async move { file.assign(&command, &shortcuts) });
        self.is_saving = true;
        cx.spawn(async move |field, cx| {
            let written = writing.await;
            let problem = match written {
                Ok(file) => {
                    cx.update(|cx| {
                        cx.global_mut::<Keys>().use_file(file);
                        cx.refresh_windows();
                    });
                    None
                }
                Err(problem) => Some(problem),
            };
            let _ = field.update(cx, |field, cx| {
                field.is_saving = false;
                field.problem = problem;
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for ShortcutField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let is_recording = self.recording.is_some();
        let explanation = self.explanation;
        let keys = cx.global::<Keys>().keymap.keys_of(&self.command, false);
        let has_keys = !keys.is_empty();
        let shown = match (is_recording, has_keys) {
            (true, _) => WAITING_FOR_KEYS.to_owned(),
            (false, true) => keys,
            (false, false) => NO_SHORTCUT.to_owned(),
        };
        let spoken = format!("Shortcut: {shown}");
        let selector = format!("styles-shortcut-{shown}");
        let recorder = button("styles-shortcut", shown, &self.recorder, cx)
            .debug_selector(move || selector)
            .aria_label(spoken)
            .min_w(px(LEAST_WIDTH))
            .when(is_recording, |button| button.border_color(theme.accent))
            .when(self.is_saving, |button| button.opacity(DISABLED_OPACITY))
            .tooltip(move |window, cx| Tooltip::new(explanation).build(window, cx))
            .on_click(cx.listener(|field, _, window, cx| field.switch_recording(window, cx)))
            .a11y_disabled(self.is_saving);
        let remover = (has_keys && !is_recording && !self.is_saving).then(|| {
            button("styles-remove-shortcut", "Clear", &self.remover, cx)
                .debug_selector(|| REMOVE.into())
                .aria_label(REMOVE)
                .on_click(cx.listener(|field, _, window, cx| {
                    window.focus(&field.recorder, cx);
                    field.assign(Vec::new(), cx);
                }))
                .a11y_disabled(false)
        });
        let problem = self.problem.clone().map(|problem| {
            let selector = format!("shortcut-problem-{problem}");
            div()
                .id("styles-shortcut-problem")
                .debug_selector(move || selector)
                .role(gpui::Role::Alert)
                .aria_label(problem.clone())
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(small_font_size())
                .text_color(theme.muted)
                .child(problem)
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(space(8.0))
            .child("Shortcut")
            .child(recorder)
            .children(remover)
            .children(problem)
    }
}
