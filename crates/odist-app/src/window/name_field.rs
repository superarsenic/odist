use super::dialogs::field;
use super::fields::labelled;
use crate::editor::{EditorView, NamedPart};
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div,
};
use gpui_component::input::{Input, InputEvent, InputState};

pub struct NameField {
    label: &'static str,
    named: Option<(Entity<EditorView>, NamedPart)>,
    shown: String,
    typed: Entity<InputState>,
    _typing: Subscription,
}

impl NameField {
    pub fn new(label: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder("None"));
        let typing = cx.subscribe_in(&typed, window, |field, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                field.accept(window, cx);
            }
        });
        Self {
            label,
            named: None,
            shown: String::new(),
            typed,
            _typing: typing,
        }
    }

    pub fn follow(
        &mut self,
        named: Option<(Entity<EditorView>, NamedPart)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = named
            .as_ref()
            .and_then(|(view, part)| view.read(cx).page().name_of(*part))
            .unwrap_or_default();
        if self.named == named && self.shown == name {
            return;
        }
        self.named = named;
        self.show(name, window, cx);
    }

    fn show(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.shown.clone_from(&name);
        self.typed.update(cx, |typed, cx| {
            if typed.value() != name {
                typed.set_value(name, window, cx);
            }
        });
        cx.notify();
    }

    pub fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, part)) = self.named.clone() else {
            return;
        };
        let typed = self.typed.read(cx).value().to_string();
        if typed == self.shown {
            return;
        }
        view.update(cx, |view, cx| view.set_name(part, &typed, window, cx));
        let name = view.read(cx).page().name_of(part).unwrap_or_default();
        self.show(name, window, cx);
    }
}

impl Render for NameField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = self.label;
        let input = Input::new(&self.typed).aria_label(label);
        let input = div()
            .debug_selector(move || format!("field-{label}"))
            .w_full()
            .flex()
            .child(field(&self.typed, input, window, cx).min_w_0());
        labelled(label, input, cx)
    }
}
