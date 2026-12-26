use super::dialogs::field;
use crate::editor::EditorView;
use crate::theme::{FONT_SIZE, Theme};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, Role, StatefulInteractiveElement, Styled,
    Subscription, Window, actions, anchored, deferred, div, px,
};
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use scribe_core::Id;

actions!(label_field, [Dismiss]);

const CONTEXT: &str = "ScribeLabelField";
const LEAST_WIDTH: f32 = 240.0;
const FROM_THE_EDGES: f32 = 8.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Dismiss, Some(CONTEXT))]);
}

pub enum LabelEvent {
    Accepted(String),
    Dismissed,
}

pub struct LabelField {
    view: Entity<EditorView>,
    callout: Id,
    label: Entity<InputState>,
    container: FocusHandle,
    _changes: [Subscription; 2],
}

impl EventEmitter<LabelEvent> for LabelField {}

impl LabelField {
    pub fn new(
        view: Entity<EditorView>,
        callout: Id,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let shown = view.read(cx).page().label_of_box(callout);
        let label =
            cx.new(|cx| InputState::new(window, cx).default_value(shown.unwrap_or_default()));
        label.update(cx, |label, cx| label.select_all(window, cx));
        let keys = cx.subscribe(&label, |field, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                field.accept(cx);
            }
        });
        let moves = cx.observe(&view, |_, _, cx| cx.notify());
        Self {
            view,
            callout,
            label,
            container: cx.focus_handle(),
            _changes: [keys, moves],
        }
    }

    fn accept(&self, cx: &mut Context<Self>) {
        let label = self.label.read(cx).value().to_string();
        cx.emit(LabelEvent::Accepted(label));
    }
}

impl Focusable for LabelField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.label.focus_handle(cx)
    }
}

impl Render for LabelField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let place = self.view.read(cx).label_place(self.callout);
        let place = place.unwrap_or_default();
        let input = Input::new(&self.label).aria_label("Label");
        let panel = div()
            .id("label-field")
            .debug_selector(|| "label-field".into())
            .role(Role::Dialog)
            .aria_label("Label of the box")
            .key_context(CONTEXT)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(LabelEvent::Dismissed)))
            .on_mouse_down_out(cx.listener(|field, _, _, cx| field.accept(cx)))
            .occlude()
            .w(place.size.width.max(px(LEAST_WIDTH)))
            .flex()
            .bg(theme.popup)
            .text_size(FONT_SIZE)
            .text_color(theme.text)
            .child(field(&self.label, input, window, cx))
            .focus_trap("label-field-focus", &self.container);
        let popup = anchored()
            .position(place.origin)
            .snap_to_window_with_margin(px(FROM_THE_EDGES))
            .child(panel);
        deferred(popup)
    }
}
