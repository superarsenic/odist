use super::box_choices::{BoxColor, box_color_swatches};
use super::button::button;
use super::chooser::{Chooser, ChooserEvent, FontOffer, Picked};
use super::color_chooser::{ColorChooser, ColorEvent};
use super::dialogs::field;
use super::fields::{
    Choices, DISABLED_OPACITY, NumberEdited, NumberField, NumberKind, Shown, choice_field, choices,
    labelled_in, section, show_choice,
};
use super::menu_bar::below;
use super::paragraph_fields::{
    BELOW_A_FIELD, color_field, font_field, in_a_row, letters, switch_button,
};
use super::styles_dialog::LONGEST_NAME;
use crate::editor::EditorView;
use crate::files::Project;
use crate::theme::font_size;
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    div, prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use odist_core::StyleRef;
use odist_core::style::{BoxChanges, BoxEdge, BoxLook, BoxStyleRef};
use std::sync::Arc;

const PLACE: &str = "styles-";
const AS_IN_THE_PARAGRAPH: &str = "As in the paragraph";
const TENTHS: f64 = 10.0;
const EDGES: [&str; 4] = [
    "None",
    "At the start of the lines",
    "On both sides",
    "All around",
];
const LABELLED: [&str; 2] = ["Shown", "None"];
const SIZE: NumberKind = NumberKind {
    label: "Size",
    least: 4.0,
    most: 400.0,
    step: 1.0,
    decimals: 1,
    unit: "pt",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Letter {
    Bold,
    Italic,
}

enum Popup {
    Fonts(Entity<Chooser>),
    Colors(BoxColor, Entity<ColorChooser>),
}

struct OpenPopup {
    popup: Popup,
    before: Option<FocusHandle>,
    _changes: Vec<Subscription>,
}

struct LabelText {
    usual: String,
    typed: Entity<InputState>,
    _typing: Subscription,
}

pub struct BoxForm {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    style: BoxStyleRef,
    look: BoxLook,
    own: BoxChanges,
    is_enabled: bool,
    edge: Entity<SelectState<Choices>>,
    labelled: Entity<SelectState<Choices>>,
    label: LabelText,
    size: Entity<NumberField>,
    font: FocusHandle,
    inheriting: [FocusHandle; 2],
    open: Option<OpenPopup>,
    _changes: [Subscription; 3],
}

fn edge_index(look: &BoxLook) -> usize {
    let mut edges = BoxEdge::ALL.iter();
    edges.position(|edge| *edge == look.edge).unwrap_or(0)
}

impl BoxForm {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let style = BoxStyleRef::default();
        let styles = &project.read(cx).styles().boxes;
        let look = styles.look(style).unwrap_or_else(BoxLook::usual);
        let edge = choices(&EDGES, edge_index(&look), window, cx);
        let labelled = choices(&LABELLED, usize::from(!look.labelled), window, cx);
        let size = cx.new(|cx| {
            let field = NumberField::or_without(SIZE, SIZE.least, AS_IN_THE_PARAGRAPH, window, cx);
            field.in_place(PLACE)
        });
        let changes = [
            cx.subscribe(&edge, |form, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    form.change(cx, |own| own.edge = Some(BoxEdge::ALL[*index]));
                }
            }),
            cx.subscribe(&labelled, |form, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    form.change(cx, |own| own.labelled = Some(*index == 0));
                }
            }),
            cx.subscribe(&size, |form, _, edited: &NumberEdited, cx| {
                form.set_size(edited.0, cx);
            }),
        ];
        let label = Self::label_text(String::new(), None, window, cx);
        Self {
            project,
            view: None,
            style,
            look,
            own: BoxChanges::default(),
            is_enabled: true,
            edge,
            labelled,
            label,
            size,
            font: cx.focus_handle().tab_stop(true),
            inheriting: [(); 2].map(|()| cx.focus_handle()),
            open: None,
            _changes: changes,
        }
    }

    fn label_text(
        usual: String,
        text: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> LabelText {
        let typed = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| text.chars().count() <= LONGEST_NAME)
                .placeholder(usual.clone())
                .default_value(text.unwrap_or_default().to_owned())
        });
        let typing = cx.subscribe(&typed, |form, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                form.accept_label(cx);
            }
        });
        LabelText {
            usual,
            typed,
            _typing: typing,
        }
    }

    pub fn shown_look(&self, cx: &App) -> BoxLook {
        let mut look = self.look.clone();
        if let Some(Popup::Fonts(chooser)) = self.open.as_ref().map(|open| &open.popup)
            && let Some(family) = chooser.read(cx).highlighted_font()
        {
            look.font = Some(family);
        }
        look
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        style: BoxStyleRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.view = view;
        let project = self.project.read(cx);
        let is_enabled = project.can_change_look();
        let body = project
            .resolved_styles()
            .paragraph(StyleRef::Body)
            .font_size;
        let styles = &project.styles().boxes;
        let Some(look) = styles.look(style) else {
            return;
        };
        let own = styles.changes(style).cloned().unwrap_or_default();
        let usual = styles.name(style).unwrap_or_default();
        let is_other_style = self.style != style || self.label.usual != usual;
        if !is_other_style && self.is_enabled == is_enabled && self.look == look && self.own == own
        {
            return;
        }
        if is_other_style || self.look.label != look.label {
            self.label = Self::label_text(usual, look.label.as_deref(), window, cx);
        }
        self.style = style;
        self.is_enabled = is_enabled;
        self.look = look;
        self.own = own;
        show_choice(&self.edge, edge_index(&self.look), window, cx);
        let labelled = usize::from(!self.look.labelled);
        show_choice(&self.labelled, labelled, window, cx);
        let size = self.look.size_tenths;
        let shown = size.map_or(Shown::mixed(body), |tenths| {
            Shown::number(f64::from(tenths) / TENTHS)
        });
        self.size.update(cx, |field, cx| {
            field.show_as(SIZE, shown, is_enabled, window, cx);
        });
        cx.notify();
    }

    pub fn accept_typed(&mut self, cx: &mut Context<Self>) {
        self.accept_label(cx);
        let size = self.size.read(cx).unaccepted(cx);
        if let Some(size) = size {
            self.set_size(size, cx);
        }
    }

    fn accept_label(&self, cx: &mut Context<Self>) {
        let typed = self.label.typed.read(cx).value().trim().to_owned();
        if self.is_enabled && self.look.label.as_deref().unwrap_or_default() != typed {
            let label = (!typed.is_empty()).then(|| Arc::from(typed));
            self.change(cx, |own| own.label = Some(label));
        }
    }

    fn set_size(&self, points: f64, cx: &mut Context<Self>) {
        let tenths = (points * TENTHS).round() as u16;
        self.change(cx, |own| own.size_tenths = Some(Some(tenths)));
    }

    fn change(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut BoxChanges)) {
        let style = self.style;
        self.project.update(cx, |project, cx| {
            project.change_styles(
                |styles| {
                    let own = styles.boxes.changes(style).cloned();
                    let mut own = own.unwrap_or_default();
                    change(&mut own);
                    styles.boxes.set_changes(style, own);
                },
                cx,
            );
        });
    }

    fn close_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.open.take();
        if let Some(before) = open.and_then(|open| open.before) {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    fn switch_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = |open: &OpenPopup| matches!(open.popup, Popup::Fonts(_));
        if self.open.as_ref().is_some_and(is_open) || !self.is_enabled {
            return self.close_popup(window, cx);
        }
        let project = self.project.read(cx);
        let body = project.resolved_styles().paragraph(StyleRef::Body);
        let current = (self.look.font.clone(), Arc::clone(&body.font_family));
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let offer = FontOffer::of(project, page, current);
        let chooser = cx.new(|cx| Chooser::fonts(offer, window, cx));
        window.focus(&chooser.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&chooser, window, |form, _, event, window, cx| {
            form.close_popup(window, cx);
            if let ChooserEvent::Picked(Picked::Font(family)) = event {
                form.change(cx, |own| own.font = Some(Some(Arc::clone(family))));
            }
        });
        let highlighted = cx.observe(&chooser, |_, _, cx| cx.notify());
        self.open = Some(OpenPopup {
            popup: Popup::Fonts(chooser),
            before: Some(self.font.clone()),
            _changes: vec![answer, highlighted],
        });
        cx.notify();
    }

    fn switch_colors(&mut self, color: BoxColor, window: &mut Window, cx: &mut Context<Self>) {
        let is_open =
            |open: &OpenPopup| matches!(open.popup, Popup::Colors(shown, _) if shown == color);
        if self.open.as_ref().is_some_and(is_open) || !self.is_enabled {
            return self.close_popup(window, cx);
        }
        let before = window.focused(cx);
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let swatches = box_color_swatches(color, has_pages, cx);
        let current = color.of(&self.look);
        let colors = cx.new(|cx| ColorChooser::new(color.label(), swatches, current, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, move |form, _, event, window, cx| {
            form.close_popup(window, cx);
            if let ColorEvent::Picked(picked) = event {
                form.change(cx, |own| color.set(own, *picked));
            }
        });
        self.open = Some(OpenPopup {
            popup: Popup::Colors(color, colors),
            before,
            _changes: vec![answer],
        });
        cx.notify();
    }

    fn color(&self, color: BoxColor, cx: &mut Context<Self>) -> AnyElement {
        let label = color.label();
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let choice = color.of(&self.look);
        let shown = choice.map(|choice| color.on_page(choice, has_pages, cx));
        let text = choice.map_or_else(
            || color.without().to_owned(),
            |choice| choice.text().into_owned(),
        );
        let popup = self.open.as_ref().and_then(|open| match &open.popup {
            Popup::Colors(open, colors) if *open == color => {
                Some(below(BELOW_A_FIELD, colors.clone()).into_any_element())
            }
            _ => None,
        });
        let field = color_field(label, shown, text, popup, cx)
            .on_click(cx.listener(move |form, _, window, cx| {
                form.switch_colors(color, window, cx);
            }))
            .a11y_disabled(!self.is_enabled);
        labelled_in(PLACE, label, color.is_changed(&self.own), field, cx)
    }

    fn choice(
        &self,
        label: &'static str,
        select: &Entity<SelectState<Choices>>,
        is_changed: bool,
        cx: &App,
    ) -> AnyElement {
        let field = choice_field(select, PLACE, label, self.is_enabled, cx);
        labelled_in(PLACE, label, is_changed, field, cx)
    }

    fn label_field(&self, window: &Window, cx: &App) -> AnyElement {
        let is_enabled = self.is_enabled && self.look.labelled;
        let input = Input::new(&self.label.typed)
            .aria_label("Label text")
            .disabled(!is_enabled);
        let shown = field(&self.label.typed, input, window, cx)
            .debug_selector(|| "styles-field-Label text".into())
            .when(!is_enabled, |field| field.opacity(DISABLED_OPACITY));
        labelled_in(PLACE, "Label text", self.own.label.is_some(), shown, cx)
    }

    fn with_inheriting(
        &self,
        index: usize,
        what: &'static str,
        content: impl IntoElement,
        has_own: bool,
        inherit: fn(&mut BoxChanges),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = format!("{what} as in the paragraph");
        let inherit = has_own.then(|| {
            button(name.clone(), "Clear", &self.inheriting[index], cx)
                .aria_label(name.clone())
                .debug_selector(move || name)
                .on_click(cx.listener(move |form, _, _, cx| form.change(cx, inherit)))
                .a11y_disabled(!self.is_enabled)
        });
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(div().flex_1().min_w_0().child(content))
            .children(inherit)
            .into_any_element()
    }

    fn font(&self, cx: &mut Context<Self>) -> AnyElement {
        let popup = self.open.as_ref().and_then(|open| match &open.popup {
            Popup::Fonts(fonts) => Some(below(BELOW_A_FIELD, fonts.clone()).into_any_element()),
            Popup::Colors(..) => None,
        });
        let own = self.look.font.clone();
        let has_own = own.is_some();
        let id = format!("{PLACE}font");
        let field = font_field(id, &self.font, (own, AS_IN_THE_PARAGRAPH), popup, cx)
            .on_click(cx.listener(|form, _, window, cx| form.switch_fonts(window, cx)))
            .a11y_disabled(!self.is_enabled);
        let inherit = |own: &mut BoxChanges| own.font = Some(None);
        let row = self.with_inheriting(0, "Font", field, has_own, inherit, cx);
        labelled_in(PLACE, "Font", self.own.font.is_some(), row, cx)
    }

    fn size(&self, cx: &mut Context<Self>) -> AnyElement {
        let has_own = self.look.size_tenths.is_some();
        let inherit = |own: &mut BoxChanges| own.size_tenths = Some(None);
        let row = self.with_inheriting(1, "Size", self.size.clone(), has_own, inherit, cx);
        let is_changed = self.own.size_tenths.is_some();
        labelled_in(PLACE, SIZE.label, is_changed, row, cx)
    }

    fn letters(&self, cx: &mut Context<Self>) -> AnyElement {
        let buttons = [
            (Letter::Bold, "Bold", "B", self.look.bold),
            (Letter::Italic, "Italic", "I", self.look.italic),
        ];
        let mut shown = Vec::new();
        for (letter, name, text, is_on) in buttons {
            let button = switch_button(format!("{PLACE}{name}"), name.into(), is_on, cx)
                .child(letters(text))
                .on_click(cx.listener(move |form, _, _, cx| {
                    form.change(cx, |own| match letter {
                        Letter::Bold => own.bold = Some(!is_on),
                        Letter::Italic => own.italic = Some(!is_on),
                    });
                }))
                .a11y_disabled(!self.is_enabled);
            shown.push(button.into_any_element());
        }
        let is_changed = self.own.bold.is_some() || self.own.italic.is_some();
        labelled_in(PLACE, "Letters", is_changed, in_a_row(shown), cx)
    }
}

impl Render for BoxForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .pr(px(14.0))
            .text_size(font_size())
            .child(section("BOX", cx))
            .child(self.color(BoxColor::Background, cx))
            .child(self.choice("Edge line", &self.edge, self.own.edge.is_some(), cx))
            .child(self.color(BoxColor::Edge, cx))
            .child(section("LABEL", cx))
            .child(self.choice("Label", &self.labelled, self.own.labelled.is_some(), cx))
            .child(self.label_field(window, cx))
            .child(self.color(BoxColor::Label, cx))
            .child(section("TEXT IN THE BOX", cx))
            .child(self.font(cx))
            .child(self.size(cx))
            .child(self.letters(cx))
            .child(self.color(BoxColor::Text, cx))
    }
}
