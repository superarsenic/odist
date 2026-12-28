use super::button::button;
use super::dialogs::{Dismiss, error_text, field, frame, heading};
use super::fields::section;
use crate::platform::room_in;
use crate::theme::Theme;
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use gpui_component::FocusTrapElement;
use gpui_component::input::{Input, InputEvent, InputState};
use odist_core::edit::{ChapterDetails, OwnField};

const WIDTH: f32 = 520.0;
const LABEL_WIDTH: f32 = 60.0;
const NAME_WIDTH: f32 = 160.0;
const MOST_HEIGHT_OF_FIELDS: f32 = 260.0;
const AROUND: f32 = 32.0;

pub enum DetailsEvent {
    Accepted(ChapterDetails),
    Dismissed,
}

struct Entry {
    text: Entity<InputState>,
    _changes: Subscription,
}

struct Row {
    name: Entry,
    value: Entry,
    remove: FocusHandle,
}

pub struct DetailsDialog {
    title: Entry,
    author: Entry,
    own: Vec<Row>,
    own_name: String,
    error: Option<SharedString>,
    fields_scroll: ScrollHandle,
    container: FocusHandle,
    use_name: FocusHandle,
    add: FocusHandle,
    buttons: [FocusHandle; 2],
}

impl EventEmitter<DetailsEvent> for DetailsDialog {}

impl DetailsDialog {
    pub fn new(
        details: &ChapterDetails,
        own_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let own = details.own.iter();
        let own = own.map(|field| Self::row(field, window, cx)).collect();
        Self {
            title: Self::entry(&details.title, "As the chapter is called", window, cx),
            author: Self::entry(&details.author, "Author", window, cx),
            own,
            own_name,
            error: None,
            fields_scroll: ScrollHandle::new(),
            container: cx.focus_handle(),
            use_name: cx.focus_handle(),
            add: cx.focus_handle(),
            buttons: [cx.focus_handle(), cx.focus_handle()],
        }
    }

    fn entry(
        text: &str,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entry {
        let text = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(text.to_owned())
        });
        let changes = cx.subscribe(&text, |dialog, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => dialog.accept(cx),
            InputEvent::Change => {
                dialog.error = None;
                cx.notify();
            }
            _ => {}
        });
        Entry {
            text,
            _changes: changes,
        }
    }

    fn row(field: &OwnField, window: &mut Window, cx: &mut Context<Self>) -> Row {
        Row {
            name: Self::entry(&field.name, "Name", window, cx),
            value: Self::entry(&field.value, "Value", window, cx),
            remove: cx.focus_handle(),
        }
    }

    pub fn refuse(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    fn typed(&self, cx: &App) -> ChapterDetails {
        let text = |entry: &Entry| entry.text.read(cx).value().to_string();
        let own = self.own.iter().map(|row| OwnField {
            name: text(&row.name),
            value: text(&row.value),
        });
        ChapterDetails {
            title: text(&self.title),
            author: text(&self.author),
            own: own.collect(),
        }
    }

    fn accept(&self, cx: &mut Context<Self>) {
        cx.emit(DetailsEvent::Accepted(self.typed(cx)));
    }

    fn add_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = Self::row(&OwnField::default(), window, cx);
        window.focus(&row.name.text.focus_handle(cx), cx);
        self.own.push(row);
        self.fields_scroll.scroll_to_bottom();
        cx.notify();
    }

    fn remove_field(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.own.len() {
            self.own.remove(index);
            self.error = None;
            window.focus(&self.add, cx);
            cx.notify();
        }
    }

    fn use_own_name(&self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.own_name.clone();
        self.author.text.update(cx, |author, cx| {
            author.set_value(name, window, cx);
            author.focus(window, cx);
        });
        cx.notify();
    }

    fn labelled(entry: &Entry, label: &'static str, window: &Window, cx: &App) -> gpui::Div {
        let input = Input::new(&entry.text).aria_label(label);
        div()
            .flex()
            .items_center()
            .gap(space(8.0))
            .child(
                div()
                    .flex_none()
                    .w(px(LABEL_WIDTH))
                    .text_color(Theme::of(cx).muted)
                    .child(label),
            )
            .child(
                field(&entry.text, input, window, cx)
                    .debug_selector(move || format!("details-{label}")),
            )
    }

    fn own_fields(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for (index, row) in self.own.iter().enumerate() {
            let number = index + 1;
            let name = Input::new(&row.name.text).aria_label(format!("Name of field {number}"));
            let value = Input::new(&row.value.text).aria_label(format!("Value of field {number}"));
            let remove = button(("remove-field", index), "Remove", &row.remove, cx)
                .debug_selector(move || format!("remove-field-{number}"))
                .aria_label(format!("Remove field {number}"))
                .on_click(cx.listener(move |dialog, _, window, cx| {
                    dialog.remove_field(index, window, cx);
                }));
            let shown = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(space(6.0))
                .child(
                    div().flex_none().flex().w(px(NAME_WIDTH)).child(
                        field(&row.name.text, name, window, cx)
                            .debug_selector(move || format!("field-name-{number}")),
                    ),
                )
                .child(
                    field(&row.value.text, value, window, cx)
                        .debug_selector(move || format!("field-value-{number}")),
                )
                .child(remove);
            rows.push(shown.into_any_element());
        }
        rows
    }
}

impl Focusable for DetailsDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.title.text.focus_handle(cx)
    }
}

impl Render for DetailsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_other_author = *self.author.text.read(cx).value() != *self.own_name;
        let use_name = (is_other_author && !self.own_name.is_empty()).then(|| {
            button("use-my-name", "Use my name", &self.use_name, cx)
                .on_click(cx.listener(|dialog, _, window, cx| dialog.use_own_name(window, cx)))
        });
        let rows = self.own_fields(window, cx);
        let own = (!rows.is_empty()).then(|| {
            div()
                .id("own-fields")
                .max_h(px(MOST_HEIGHT_OF_FIELDS))
                .min_h_0()
                .track_scroll(&self.fields_scroll)
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(space(6.0))
                .children(rows)
        });
        let add = button("add-field", "Add a field", &self.add, cx)
            .on_click(cx.listener(|dialog, _, window, cx| dialog.add_field(window, cx)));
        let cancel = button("cancel", "Cancel", &self.buttons[0], cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(DetailsEvent::Dismissed)));
        let save = button("save", "Save", &self.buttons[1], cx)
            .on_click(cx.listener(|dialog, _, _, cx| dialog.accept(cx)));
        frame(WIDTH, cx)
            .role(Role::Dialog)
            .aria_label("Chapter details")
            .debug_selector(|| "details-dialog".into())
            .max_h(room_in(window).height - px(AROUND))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(DetailsEvent::Dismissed)))
            .child(heading("Chapter details"))
            .child(Self::labelled(&self.title, "Title", window, cx))
            .child(Self::labelled(&self.author, "Author", window, cx).children(use_name))
            .child(section("OWN FIELDS", cx))
            .children(own)
            .child(div().flex().child(add))
            .children(self.error.clone().map(error_text))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(space(8.0))
                    .child(cancel)
                    .child(save),
            )
            .focus_trap("details", &self.container)
    }
}
