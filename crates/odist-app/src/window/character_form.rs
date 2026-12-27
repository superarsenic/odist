use super::button::button;
use super::chooser::{Chooser, ChooserEvent, FontOffer, Picked};
use super::color_chooser::{ColorChooser, ColorEvent, Swatch};
use super::fields::{NumberEdited, NumberField, NumberKind, Shown, labelled_in, section};
use super::menu_bar::below;
use super::paragraph_fields::{
    BELOW_A_FIELD, Measure, color_field, font_field, in_a_row, letters, switch_button,
};
use super::toolbar::{color_on_page, swatches_for};
use crate::editor::EditorView;
use crate::files::Project;
use crate::theme::font_size;
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    div,
};
use gpui_base::A11yDisabledExt;
use odist_commands::Contents;
use odist_core::style::{CharacterChanges, CharacterLook, LineSpacingRule, TENTHS_OF_A_POINT};
use odist_core::{CharacterStyleRef, ColorChoice, Look, StyleRef};
use std::sync::Arc;

const PLACE: &str = "styles-";
const AS_IN_THE_PARAGRAPH: &str = "As in the paragraph";
const NO_HIGHLIGHT: &str = "No highlight";
const SIZE: NumberKind = NumberKind {
    label: "Size",
    least: 4.0,
    most: 400.0,
    step: 1.0,
    decimals: 1,
    unit: "pt",
};
const LETTERS: [(Look, &str, &str); 8] = [
    (Look::BOLD, "Bold", "B"),
    (Look::ITALIC, "Italic", "I"),
    (Look::UNDERLINE, "Underline", "U"),
    (Look::STRIKETHROUGH, "Strikethrough", "S"),
    (Look::ALL_CAPS, "All caps", "AA"),
    (Look::SMALL_CAPS, "Small caps", "Aa"),
    (Look::SUPERSCRIPT, "Superscript", "x²"),
    (Look::SUBSCRIPT, "Subscript", "x₂"),
];

enum Popup {
    Fonts(Entity<Chooser>),
    Colors(Contents, Entity<ColorChooser>),
}

struct OpenPopup {
    popup: Popup,
    before: Option<FocusHandle>,
    _changes: Vec<Subscription>,
}

pub struct CharacterForm {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    style: CharacterStyleRef,
    look: CharacterLook,
    own: CharacterChanges,
    is_enabled: bool,
    size: Entity<NumberField>,
    spacing: Entity<NumberField>,
    font: FocusHandle,
    inheriting: [FocusHandle; 2],
    open: Option<OpenPopup>,
    _changes: [Subscription; 2],
}

fn spacing_kind() -> NumberKind {
    Measure::LetterSpacing.kind(LineSpacingRule::ALL[0])
}

const fn label_of(contents: Contents) -> &'static str {
    match contents {
        Contents::Highlights => "Highlight",
        _ => "Colour",
    }
}

const fn without(contents: Contents) -> &'static str {
    match contents {
        Contents::Highlights => NO_HIGHLIGHT,
        _ => AS_IN_THE_PARAGRAPH,
    }
}

impl CharacterForm {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let size = cx.new(|cx| {
            let field = NumberField::or_without(SIZE, SIZE.least, AS_IN_THE_PARAGRAPH, window, cx);
            field.in_place(PLACE)
        });
        let spacing =
            cx.new(|cx| NumberField::new(spacing_kind(), 0.0, window, cx).in_place(PLACE));
        let changes = [
            cx.subscribe(&size, |form, _, edited: &NumberEdited, cx| {
                form.set_size(edited.0, cx);
            }),
            cx.subscribe(&spacing, |form, _, edited: &NumberEdited, cx| {
                form.set_spacing(edited.0, cx);
            }),
        ];
        Self {
            project,
            view: None,
            style: CharacterStyleRef::Emphasis,
            look: CharacterLook::default(),
            own: CharacterChanges::default(),
            is_enabled: true,
            size,
            spacing,
            font: cx.focus_handle().tab_stop(true),
            inheriting: [(); 2].map(|()| cx.focus_handle()),
            open: None,
            _changes: changes,
        }
    }

    pub fn shown_look(&self, cx: &App) -> CharacterLook {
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
        style: CharacterStyleRef,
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
        let styles = &project.styles().characters;
        let Some(look) = styles.look(style) else {
            return;
        };
        let own = styles.changes(style).cloned().unwrap_or_default();
        let is_same = self.style == style
            && self.is_enabled == is_enabled
            && self.look == look
            && self.own == own;
        if is_same {
            return;
        }
        self.style = style;
        self.is_enabled = is_enabled;
        self.look = look;
        self.own = own;
        let size = self.look.size_tenths;
        let size = size.map_or(Shown::mixed(body), |tenths| {
            Shown::number(f64::from(tenths) / TENTHS_OF_A_POINT)
        });
        self.size.update(cx, |field, cx| {
            field.show_as(SIZE, size, is_enabled, window, cx);
        });
        let spacing = self.look.letter_spacing;
        self.spacing.update(cx, |field, cx| {
            field.show(spacing, is_enabled, window, cx);
        });
        cx.notify();
    }

    pub fn accept_typed(&mut self, cx: &mut Context<Self>) {
        let size = self.size.read(cx).unaccepted(cx);
        if let Some(size) = size {
            self.set_size(size, cx);
        }
        let spacing = self.spacing.read(cx).unaccepted(cx);
        if let Some(spacing) = spacing {
            self.set_spacing(spacing, cx);
        }
    }

    fn set_size(&self, points: f64, cx: &mut Context<Self>) {
        let tenths = (points * TENTHS_OF_A_POINT).round() as u16;
        self.change(cx, |look| look.size_tenths = Some(tenths));
    }

    fn set_spacing(&self, points: f64, cx: &mut Context<Self>) {
        self.change(cx, |look| look.letter_spacing = points);
    }

    fn change(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut CharacterLook)) {
        let style = self.style;
        self.project.update(cx, |project, cx| {
            project.change_styles(
                |styles| {
                    if let Some(mut look) = styles.characters.look(style) {
                        change(&mut look);
                        styles.characters.set_look(style, &look);
                    }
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
                form.change(cx, |look| look.font = Some(Arc::clone(family)));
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

    const fn color_of(&self, contents: Contents) -> Option<ColorChoice> {
        match contents {
            Contents::Highlights => self.look.highlight,
            _ => self.look.color,
        }
    }

    fn switch_colors(&mut self, contents: Contents, window: &mut Window, cx: &mut Context<Self>) {
        let is_open =
            |open: &OpenPopup| matches!(open.popup, Popup::Colors(shown, _) if shown == contents);
        if self.open.as_ref().is_some_and(is_open) || !self.is_enabled {
            return self.close_popup(window, cx);
        }
        let before = window.focused(cx);
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let (_, swatches) = swatches_for(contents, has_pages, cx);
        let named = |swatch: Swatch| match swatch.choice {
            Some(_) => swatch,
            None => Swatch {
                label: without(contents).to_owned(),
                ..swatch
            },
        };
        let swatches = swatches.into_iter().map(named).collect();
        let current = self.color_of(contents);
        let colors =
            cx.new(|cx| ColorChooser::new(label_of(contents), swatches, current, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, move |form, _, event, window, cx| {
            form.close_popup(window, cx);
            if let ColorEvent::Picked(picked) = event {
                form.change(cx, |look| match contents {
                    Contents::Highlights => look.highlight = *picked,
                    _ => look.color = *picked,
                });
            }
        });
        self.open = Some(OpenPopup {
            popup: Popup::Colors(contents, colors),
            before,
            _changes: vec![answer],
        });
        cx.notify();
    }

    fn color(&self, contents: Contents, is_changed: bool, cx: &mut Context<Self>) -> AnyElement {
        let label = label_of(contents);
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let choice = self.color_of(contents);
        let shown = choice.map(|choice| color_on_page(contents, choice, has_pages, cx));
        let text = choice.map_or_else(
            || without(contents).to_owned(),
            |choice| choice.text().into_owned(),
        );
        let popup = self.open.as_ref().and_then(|open| match &open.popup {
            Popup::Colors(open, colors) if *open == contents => {
                Some(below(BELOW_A_FIELD, colors.clone()).into_any_element())
            }
            _ => None,
        });
        let field = color_field(label, shown, text, popup, cx)
            .on_click(cx.listener(move |form, _, window, cx| {
                form.switch_colors(contents, window, cx);
            }))
            .a11y_disabled(!self.is_enabled);
        labelled_in(PLACE, label, is_changed, field, cx)
    }

    fn with_inheriting(
        &self,
        index: usize,
        what: &'static str,
        content: impl IntoElement,
        has_own: bool,
        inherit: fn(&mut CharacterLook),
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
        let row = self.with_inheriting(0, "Font", field, has_own, |look| look.font = None, cx);
        labelled_in(PLACE, "Font", self.own.font.is_some(), row, cx)
    }

    fn size(&self, cx: &mut Context<Self>) -> AnyElement {
        let has_own = self.look.size_tenths.is_some();
        let inherit = |look: &mut CharacterLook| look.size_tenths = None;
        let row = self.with_inheriting(1, "Size", self.size.clone(), has_own, inherit, cx);
        let is_changed = self.own.size_tenths.is_some();
        labelled_in(PLACE, SIZE.label, is_changed, row, cx)
    }

    fn spacing(&self, cx: &App) -> AnyElement {
        let label = spacing_kind().label;
        let is_changed = self.own.letter_spacing.is_some();
        labelled_in(PLACE, label, is_changed, self.spacing.clone(), cx)
    }

    fn letters(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut shown = Vec::new();
        for (letter, name, text) in LETTERS {
            let is_on = self.look.look.contains(letter);
            let button = switch_button(format!("{PLACE}{name}"), name.into(), is_on, cx)
                .child(letters(text))
                .on_click(cx.listener(move |form, _, _, cx| {
                    form.change(cx, |look| {
                        look.look = if is_on {
                            look.look.without(letter)
                        } else {
                            look.look.with(letter)
                        };
                    });
                }))
                .a11y_disabled(!self.is_enabled);
            shown.push(button.into_any_element());
        }
        let is_changed = !(self.own.added.is_empty() && self.own.removed.is_empty());
        labelled_in(PLACE, "Letters", is_changed, in_a_row(shown), cx)
    }
}

impl Render for CharacterForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(space(6.0))
            .pr(px(14.0))
            .text_size(font_size())
            .child(section("TEXT", cx))
            .child(self.font(cx))
            .child(self.size(cx))
            .child(self.spacing(cx))
            .child(self.letters(cx))
            .child(self.color(Contents::TextColors, self.own.color.is_some(), cx))
            .child(self.color(Contents::Highlights, self.own.highlight.is_some(), cx))
    }
}
