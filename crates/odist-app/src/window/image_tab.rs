use super::fields::{NumberEdited, NumberField, NumberKind, Shown, labelled};
use super::name_field::NameField;
use super::panel_actions::{
    Action, CommandAsked, action, action_button, command_switch, in_two_columns,
};
use super::paragraph_fields::{in_a_row, switch_button};
use super::toolbar::{described, icon, title_of};
use crate::editor::{EditorCommand, EditorView, ImageForm, NamedPart, Page, PictureValues};
use crate::theme::space;
use crate::theme::{Theme, font_size};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, Focusable, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use gpui_base::A11yDisabledExt;
use odist_commands::Command;

const PLACE: &str = "image-";
const ICON: f32 = 18.0;
const CENTERED: &str = "editor.image.centered";

const ON_ITS_OWN_LINE: [Action; 5] = [
    action("editor.image.half", "Half width"),
    action("editor.image.full", "Full width"),
    action("editor.image.original", "Original size"),
    action("editor.image.caption", "Caption"),
    action("editor.image.move", "Move into text"),
];
const IN_TEXT: [Action; 2] = [
    action("editor.image.textHigh", "As high as text"),
    action("editor.image.move", "Move out of text"),
];
const ALIGNING: [(&str, &str); 3] = [
    ("editor.align.start", "alignStart"),
    ("editor.align.center", "alignCenter"),
    ("editor.align.end", "alignEnd"),
];

fn kind_of(form: ImageForm) -> NumberKind {
    let (least, most) = form.percents();
    NumberKind {
        label: match form {
            ImageForm::OnItsOwnLine => "Width",
            ImageForm::InText => "Height",
        },
        least: f64::from(least),
        most: f64::from(most),
        step: f64::from(form.step()),
        decimals: 0,
        unit: "%",
    }
}

pub struct ImageTab {
    view: Option<Entity<EditorView>>,
    values: Option<PictureValues>,
    size: Entity<NumberField>,
    description: Entity<NameField>,
    _sizing: Subscription,
}

impl EventEmitter<CommandAsked> for ImageTab {}

impl ImageTab {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kind = kind_of(ImageForm::OnItsOwnLine);
        let size = cx.new(|cx| NumberField::new(kind, kind.most, window, cx).in_place(PLACE));
        let sizing = cx.subscribe_in(
            &size,
            window,
            |tab, _, edited: &NumberEdited, window, cx| tab.resize(edited.0, window, cx),
        );
        Self {
            view: None,
            values: None,
            size,
            description: cx.new(|cx| NameField::new("Description", window, cx)),
            _sizing: sizing,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.size.focus_handle(cx), cx);
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let values = view
            .as_ref()
            .and_then(|view| view.update(cx, |view, _| view.picture_values()));
        if self.view == view && self.values == values {
            return;
        }
        if let Some(values) = values {
            let (kind, shown) = (kind_of(values.form), Shown::number(values.percent));
            self.size
                .update(cx, |size, cx| size.show_as(kind, shown, true, window, cx));
        }
        let place = values.map(|values| NamedPart::Picture(values.place));
        let named = view.clone().zip(place);
        self.description.update(cx, |description, cx| {
            description.follow(named, window, cx);
        });
        self.view = view;
        self.values = values;
        cx.notify();
    }

    pub fn accept_typed(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.description
            .update(cx, |description, cx| description.accept(window, cx));
        let typed = self.size.read(cx).unaccepted(cx);
        if let Some(typed) = typed.filter(|_| self.values.is_some()) {
            self.resize(typed, window, cx);
        }
    }

    fn resize(&self, percent: f64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| page.resize_picture(percent));
            });
        }
    }

    fn page<'a>(&self, cx: &'a App) -> Option<&'a Page> {
        self.view.as_ref().map(|view| view.read(cx).page())
    }

    fn alignment(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let formatting = self.page(cx).map(Page::formatting);
        let mut switches = Vec::new();
        for (id, name) in ALIGNING {
            let Some(command) = EditorCommand::called(id) else {
                continue;
            };
            let is_on = formatting.as_ref().is_some_and(|now| now.is_on(command));
            let hint = described(title_of(id), id, cx);
            let switch = switch_button(format!("{PLACE}{id}"), hint, is_on, cx)
                .child(icon(name, ICON, theme.text))
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(command) = Command::find(id) {
                        cx.emit(CommandAsked(command));
                    }
                }))
                .a11y_disabled(false);
            switches.push(switch.into_any_element());
        }
        labelled("Alignment", in_a_row(switches), cx)
    }

    fn centring(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = self.page(cx);
        let is_on = EditorCommand::called(CENTERED)
            .zip(page)
            .is_some_and(|(command, page)| match command {
                EditorCommand::Image(command) => page.is_on_on_image(command),
                _ => false,
            });
        command_switch("Centre on text", is_on, CENTERED, cx)
    }
}

impl Render for ImageTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        if let Some(values) = self.values {
            rows.push(labelled(kind_of(values.form).label, self.size.clone(), cx));
            let (further, actions) = match values.form {
                ImageForm::OnItsOwnLine => (self.alignment(cx), &ON_ITS_OWN_LINE[..]),
                ImageForm::InText => (self.centring(cx), &IN_TEXT[..]),
            };
            rows.push(further);
            rows.push(self.description.clone().into_any_element());
            let actions = actions.iter();
            let actions = actions.filter_map(|action| action_button(*action, true, None, cx));
            rows.push(in_two_columns(actions.collect()));
        }
        div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .text_size(font_size())
            .children(rows)
    }
}
