use super::button::button;
use super::dialogs::field;
use super::fields::{Choices, DISABLED_OPACITY, choice_field, choices, named_choices};
use super::toolbar::name_of_style;
use crate::files::Project;
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use odist_core::StyleRef;
use odist_core::style::{BlockField, FieldContent, LONGEST_BLOCK_NAME, MOST_VALUES, short_line};
use std::sync::Arc;

const KINDS: [&str; 2] = ["Text", "Values"];
const KIND_WIDTH: f32 = 96.0;
const SEPARATOR: char = ',';
const FIRST_VALUE: &str = "Value";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowEvent {
    Changed,
    KindChanged,
    MovedUp,
    MovedDown,
    Removed,
}

const BUTTONS: [(RowEvent, &str); 3] = [
    (RowEvent::MovedUp, "Up"),
    (RowEvent::MovedDown, "Down"),
    (RowEvent::Removed, "Remove"),
];

pub struct BlockFieldRow {
    number: usize,
    count: usize,
    is_enabled: bool,
    content: BlockField,
    styles: Vec<StyleRef>,
    title: Entity<InputState>,
    values: Entity<InputState>,
    kind: Entity<SelectState<Choices>>,
    style: Entity<SelectState<Choices>>,
    buttons: [FocusHandle; BUTTONS.len()],
    _changes: [Subscription; 4],
}

impl EventEmitter<RowEvent> for BlockFieldRow {}

fn joined(titles: &[Arc<str>]) -> String {
    titles.join(", ")
}

fn split(text: &str) -> Vec<Arc<str>> {
    let titles = text.split(SEPARATOR).filter_map(short_line);
    titles.take(MOST_VALUES).map(Arc::from).collect()
}

impl BlockFieldRow {
    pub fn new(
        project: &Entity<Project>,
        content: BlockField,
        (number, count): (usize, usize),
        is_enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let project = project.read(cx);
        let styles = project.styles().paragraphs.keys();
        let styles: Vec<StyleRef> = styles.filter(|style| !style.is_of_contents()).collect();
        let names = styles.iter().map(|style| name_of_style(project, *style));
        let names: Vec<String> = names.collect();
        let (kind, style, values) = match &content.content {
            FieldContent::Text(style) => (0, *style, String::new()),
            FieldContent::Values(titles) => (1, StyleRef::default(), joined(titles)),
        };
        let chosen = styles.iter().position(|known| *known == style);
        let title = content.title.to_string();
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| text.chars().count() <= LONGEST_BLOCK_NAME)
                .placeholder("No title")
                .default_value(title)
        });
        let values = cx.new(|cx| InputState::new(window, cx).default_value(values));
        let kind = choices(&KINDS, kind, window, cx);
        let style = named_choices(names, chosen.unwrap_or(0), window, cx);
        let changes = [
            cx.subscribe(&title, Self::follow_typing),
            cx.subscribe(&values, Self::follow_typing),
            cx.subscribe(&kind, |row, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    row.choose_kind(*index, cx);
                }
            }),
            cx.subscribe(&style, |row, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event
                    && let Some(style) = row.styles.get(*index)
                {
                    row.content.content = FieldContent::Text(*style);
                    cx.emit(RowEvent::Changed);
                }
            }),
        ];
        Self {
            number,
            count,
            is_enabled,
            content,
            styles,
            title,
            values,
            kind,
            style,
            buttons: [(); BUTTONS.len()].map(|()| cx.focus_handle()),
            _changes: changes,
        }
    }

    pub fn content(&self, cx: &App) -> BlockField {
        let title = self.title.read(cx).value();
        let content = match &self.content.content {
            FieldContent::Text(style) => FieldContent::Text(*style),
            FieldContent::Values(former) => {
                let titles = split(&self.values.read(cx).value());
                let titles = Some(titles).filter(|titles| !titles.is_empty());
                FieldContent::Values(titles.unwrap_or_else(|| former.clone()))
            }
        };
        BlockField {
            name: self.content.name.clone(),
            title: short_line(&title).unwrap_or_default().into(),
            content,
        }
    }

    pub fn focus_title(&self, window: &mut Window, cx: &mut App) {
        let focus = self.title.focus_handle(cx);
        window.focus(&focus, cx);
    }

    pub fn focus_kind(&self, window: &mut Window, cx: &mut App) {
        let focus = self.kind.focus_handle(cx);
        window.focus(&focus, cx);
    }

    fn follow_typing(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            cx.emit(RowEvent::Changed);
        }
    }

    fn choose_kind(&mut self, index: usize, cx: &mut Context<Self>) {
        let is_text = matches!(self.content.content, FieldContent::Text(_));
        if is_text == (index == 0) {
            return;
        }
        self.content.content = if is_text {
            FieldContent::Values(vec![FIRST_VALUE.into()])
        } else {
            FieldContent::Text(StyleRef::default())
        };
        cx.emit(RowEvent::KindChanged);
    }

    fn can(&self, event: RowEvent) -> bool {
        self.is_enabled
            && match event {
                RowEvent::MovedUp => self.number > 0,
                RowEvent::MovedDown => self.number + 1 < self.count,
                RowEvent::Removed => self.count > 1,
                RowEvent::Changed | RowEvent::KindChanged => true,
            }
    }

    fn typed(
        &self,
        input: &Entity<InputState>,
        name: String,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let shown = Input::new(input)
            .aria_label(name.clone())
            .disabled(!self.is_enabled);
        div()
            .debug_selector(move || name)
            .flex_1()
            .min_w_0()
            .child(field(input, shown, window, cx))
            .into_any_element()
    }
}

impl Render for BlockFieldRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let number = self.number + 1;
        let title = self.typed(&self.title, format!("Title of field {number}"), window, cx);
        let detail = match &self.content.content {
            FieldContent::Text(_) => {
                let style = choice_field(&self.style, "block-", "Style", self.is_enabled, cx);
                div().flex_1().min_w_0().child(style).into_any_element()
            }
            FieldContent::Values(_) => self.typed(
                &self.values,
                format!("Values of field {number}"),
                window,
                cx,
            ),
        };
        let mut buttons = Vec::new();
        for (index, (event, label)) in BUTTONS.into_iter().enumerate() {
            let name = format!("{label} field {number}");
            let is_enabled = self.can(event);
            let focus = self.buttons[index].clone().tab_stop(is_enabled);
            let shown = button(("field-button", index), label, &focus, cx)
                .aria_label(name.clone())
                .debug_selector(move || name)
                .track_focus(&focus)
                .when(!is_enabled, |button| button.opacity(DISABLED_OPACITY))
                .when(is_enabled, |button| {
                    button.on_click(cx.listener(move |_, _, _, cx| cx.emit(event)))
                })
                .a11y_disabled(!is_enabled);
            buttons.push(shown);
        }
        div()
            .flex()
            .items_center()
            .gap(space(6.0))
            .child(title)
            .child(
                div()
                    .debug_selector(move || format!("Kind of field {number}"))
                    .flex_none()
                    .w(px(KIND_WIDTH))
                    .child(choice_field(
                        &self.kind,
                        "block-",
                        "Kind",
                        self.is_enabled,
                        cx,
                    )),
            )
            .child(detail)
            .children(buttons)
    }
}
