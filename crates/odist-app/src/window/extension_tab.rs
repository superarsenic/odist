use super::button::button;
use super::fields::{NumberEdited, NumberField, NumberKind, labelled, section};
use super::running_extensions::RunningExtensions;
use crate::theme::{Theme, font_size, px, space};
use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, relative,
};
use odist_script::{MOST_NUMBER, Used, Widget, WidgetId};

const EMPTY: &str = "None";
const BAR_HEIGHT: f32 = 6.0;

const fn whole_number(step: f64) -> NumberKind {
    NumberKind {
        label: "",
        least: 0.0,
        most: MOST_NUMBER,
        step,
        decimals: 0,
        unit: "",
    }
}

fn used(number: f64) -> Used {
    Used::Number((number > 0.0).then_some(number))
}

pub struct WidgetUsed {
    pub serial: u32,
    pub widget: WidgetId,
    pub used: Used,
}

struct Field {
    id: WidgetId,
    number: Entity<NumberField>,
    _edited: Subscription,
}

pub struct ExtensionTab {
    extensions: Entity<RunningExtensions>,
    serial: u32,
    fields: Vec<Field>,
    buttons: Vec<(WidgetId, FocusHandle)>,
}

impl EventEmitter<WidgetUsed> for ExtensionTab {}

impl ExtensionTab {
    pub const fn new(extensions: Entity<RunningExtensions>) -> Self {
        Self {
            extensions,
            serial: 0,
            fields: Vec::new(),
            buttons: Vec::new(),
        }
    }

    pub fn follow(&mut self, serial: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.serial != serial {
            self.serial = serial;
            self.fields.clear();
            self.buttons.clear();
        }
        let widgets = self.extensions.read(cx).widgets(serial).to_vec();
        let mut fields = std::mem::take(&mut self.fields);
        let mut buttons = std::mem::take(&mut self.buttons);
        let mut place = String::new();
        for widget in widgets {
            match widget {
                Widget::Section(title) => place = title,
                Widget::Text(_) | Widget::Progress { .. } => {}
                Widget::Button { id, .. } => {
                    let known = buttons.iter().position(|(known, _)| *known == id);
                    let button = known.map(|known| buttons.swap_remove(known));
                    let button = button.unwrap_or_else(|| (id, cx.focus_handle()));
                    self.buttons.push(button);
                }
                Widget::Number {
                    id,
                    label,
                    value,
                    step,
                } => {
                    let known = fields.iter().position(|field| field.id == id);
                    let field = match known {
                        Some(known) => fields.swap_remove(known),
                        None => Self::field(id, label, &place, window, cx),
                    };
                    let shown = super::fields::Shown::number(value.unwrap_or_default());
                    field.number.update(cx, |number, cx| {
                        number.show_as(whole_number(step), shown, true, window, cx);
                    });
                    self.fields.push(field);
                }
            }
        }
        cx.notify();
    }

    fn field(
        id: WidgetId,
        label: String,
        place: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Field {
        let place = format!("{place}-");
        let number = cx.new(|cx| {
            NumberField::count(whole_number(1.0), EMPTY, window, cx)
                .in_place(place)
                .named(label)
        });
        let widget = id.clone();
        let edited = cx.subscribe(&number, move |tab, _, edited: &NumberEdited, cx| {
            cx.emit(WidgetUsed {
                serial: tab.serial,
                widget: widget.clone(),
                used: used(edited.0),
            });
        });
        Field {
            id,
            number,
            _edited: edited,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let field = self.fields.first();
        let field = field.map(|field| field.number.focus_handle(cx));
        let button = self.buttons.first().map(|(_, focus)| focus.clone());
        if let Some(first) = field.or(button) {
            window.focus(&first, cx);
        }
    }

    pub fn unaccepted(&self, cx: &App) -> Vec<WidgetUsed> {
        let typed = self.fields.iter().filter_map(|field| {
            Some(WidgetUsed {
                serial: self.serial,
                widget: field.id.clone(),
                used: used(field.number.read(cx).unaccepted(cx)?),
            })
        });
        typed.collect()
    }

    fn button(&self, id: &WidgetId, label: String, cx: &mut Context<Self>) -> Option<AnyElement> {
        let place = self.buttons.iter().position(|(known, _)| known == id)?;
        let (_, focus) = &self.buttons[place];
        let widget = id.clone();
        let pressed = cx.listener(move |tab, _, _, cx| {
            cx.emit(WidgetUsed {
                serial: tab.serial,
                widget: widget.clone(),
                used: Used::Pressed,
            });
        });
        let button = button(
            ElementId::from(("extension-button", place)),
            label,
            focus,
            cx,
        );
        let row = div().flex().child(button.on_click(pressed));
        Some(row.into_any_element())
    }

    fn number(&self, id: &WidgetId, label: String, cx: &App) -> Option<AnyElement> {
        let field = self.fields.iter().find(|field| field.id == *id)?;
        Some(labelled(label, field.number.clone(), cx))
    }
}

fn progress(index: usize, part: f64, label: String, cx: &App) -> AnyElement {
    let theme = Theme::of(cx);
    let selector = format!("progress-{label}");
    let reached = format!("reached-{label}");
    div()
        .id(("extension-progress", index))
        .debug_selector(move || selector)
        .role(Role::ProgressIndicator)
        .aria_label(SharedString::from(label))
        .h(px(BAR_HEIGHT))
        .w_full()
        .rounded(theme.radius)
        .bg(theme.pressed)
        .child(
            div()
                .debug_selector(move || reached)
                .h_full()
                .w(relative(part as f32))
                .rounded(theme.radius)
                .bg(theme.accent),
        )
        .into_any_element()
}

fn text(place: &str, text: String) -> AnyElement {
    let selector = format!("{place}-{text}");
    div()
        .debug_selector(move || selector)
        .w_full()
        .child(text)
        .into_any_element()
}

impl Render for ExtensionTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let widgets = self.extensions.read(cx).widgets(self.serial).to_vec();
        let mut place = String::new();
        let mut rows = Vec::new();
        for (index, widget) in widgets.into_iter().enumerate() {
            let row = match widget {
                Widget::Section(title) => {
                    place.clone_from(&title);
                    Some(section(title, cx))
                }
                Widget::Text(shown) => Some(text(&place, shown)),
                Widget::Progress { part, label } => Some(progress(index, part, label, cx)),
                Widget::Number { id, label, .. } => self.number(&id, label, cx),
                Widget::Button { id, label } => self.button(&id, label, cx),
            };
            rows.extend(row);
        }
        div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .text_size(font_size())
            .children(rows)
    }
}
