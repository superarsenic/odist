use super::box_choices::{BoxColor, box_color_swatches, name_of_box};
use super::color_chooser::{ColorChooser, ColorEvent};
use super::fields::{choice_field, labelled};
use super::menu_bar::below;
use super::name_field::NameField;
use super::panel_actions::{Action, CommandAsked, action, action_button, in_two_columns};
use super::paragraph_fields::{BELOW_A_FIELD, color_field};
use super::style_offer::StyleOffer;
use crate::editor::{BoxCommand, EditorCommand, EditorView, FormattingPlace, NamedPart, Page};
use crate::files::Project;
use crate::theme::font_size;
use crate::theme::space;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, Focusable, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use gpui_base::A11yDisabledExt;
use odist_core::ColorChoice;
use odist_core::edit::callout_around;
use odist_core::style::BoxStyleRef;

const ACTIONS: [Action; 3] = [
    action("editor.callout.paragraphBefore", "Paragraph above"),
    action("editor.callout.paragraphAfter", "Paragraph below"),
    action("editor.callout.remove", "Remove box"),
];
const EDIT_STYLES: Action = action("editor.callout.styles", "Edit box styles…");

struct OpenColors {
    colors: Entity<ColorChooser>,
    _answer: Subscription,
}

pub struct BoxTab {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    seen: Option<FormattingPlace>,
    styles: Option<StyleOffer<BoxStyleRef>>,
    label: Entity<NameField>,
    colors: Option<OpenColors>,
}

impl EventEmitter<CommandAsked> for BoxTab {}

impl BoxTab {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            project,
            view: None,
            seen: None,
            styles: None,
            label: cx.new(|cx| NameField::new("Label", window, cx)),
            colors: None,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(styles) = &self.styles {
            window.focus(&styles.select.focus_handle(cx), cx);
        }
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = view.as_ref().map(|view| view.read(cx).page());
        let place = page.map(Page::formatting_place);
        if self.view == view && self.seen == place {
            return;
        }
        let current = page.and_then(Page::box_style);
        let callout = page.and_then(|page| callout_around(page.document(), page.selection()));
        let callout = callout.map(|callout| NamedPart::Box(callout.id));
        let named = view.clone().zip(callout);
        self.seen = place;
        self.view = view;
        self.label
            .update(cx, |label, cx| label.follow(named, window, cx));
        self.follow_style(current, window, cx);
        cx.notify();
    }

    fn follow_style(
        &mut self,
        current: Option<BoxStyleRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = current else {
            self.styles = None;
            self.colors = None;
            return;
        };
        let project = self.project.read(cx);
        let styles: Vec<_> = project.styles().boxes.keys().collect();
        let names = styles.iter().map(|style| name_of_box(project, *style));
        let offered = (styles.clone(), names.collect());
        let former = self.styles.take();
        let choose = Self::choose_style;
        let styles = StyleOffer::following(former, offered, current, choose, window, cx);
        self.styles = Some(styles);
    }

    fn choose_style(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let styles = self.styles.as_ref();
        let Some(style) = styles.and_then(|styles| styles.style(index)) else {
            return;
        };
        if self.page(cx).and_then(Page::box_style) != Some(style) {
            self.run(BoxCommand::Toggle(style), window, cx);
        }
    }

    pub fn accept_typed(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.label.update(cx, |label, cx| label.accept(window, cx));
    }

    fn page<'a>(&self, cx: &'a App) -> Option<&'a Page> {
        self.view.as_ref().map(|view| view.read(cx).page())
    }

    fn run(&self, command: BoxCommand, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| page.run(EditorCommand::Box(command)));
            });
        }
    }

    fn own_color(&self, cx: &App) -> Option<ColorChoice> {
        self.page(cx).and_then(Page::box_color)
    }

    fn switch_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.colors.take().is_some() {
            return cx.notify();
        }
        let before = window.focused(cx);
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let color = BoxColor::OfOneBox;
        let swatches = box_color_swatches(color, has_pages, cx);
        let current = self.own_color(cx);
        let colors = cx.new(|cx| ColorChooser::new(color.label(), swatches, current, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, move |tab, _, event, window, cx| {
            tab.colors = None;
            if let Some(before) = &before {
                window.focus(before, cx);
            }
            if let ColorEvent::Picked(color) = event {
                tab.run(BoxCommand::Color(*color), window, cx);
            }
            cx.notify();
        });
        self.colors = Some(OpenColors {
            colors,
            _answer: answer,
        });
        cx.notify();
    }

    fn color(&self, cx: &mut Context<Self>) -> AnyElement {
        let color = BoxColor::OfOneBox;
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let own = self.own_color(cx);
        let shown = own.map(|own| color.on_page(own, has_pages, cx));
        let text = own.map_or_else(|| color.without().to_owned(), |own| own.text().into_owned());
        let popup = self.colors.as_ref();
        let popup = popup.map(|open| below(BELOW_A_FIELD, open.colors.clone()));
        let field = color_field(color.label(), shown, text, popup, cx)
            .on_click(cx.listener(|tab, _, window, cx| tab.switch_colors(window, cx)))
            .a11y_disabled(false);
        labelled(color.label(), field, cx)
    }
}

impl Render for BoxTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        if let Some(styles) = &self.styles {
            let style = choice_field(&styles.select, "", "Box style", true, cx);
            rows.push(labelled("Box style", style, cx));
            rows.push(self.color(cx));
            rows.push(self.label.clone().into_any_element());
            let mut actions = ACTIONS.to_vec();
            if self.project.read(cx).can_change_look() {
                actions.push(EDIT_STYLES);
            }
            let actions = actions.into_iter();
            let actions = actions.filter_map(|action| action_button(action, true, None, cx));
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
