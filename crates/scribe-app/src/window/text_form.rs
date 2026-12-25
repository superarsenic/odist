use super::button::button;
use super::chooser::{Chooser, ChooserEvent, FontOffer, Picked};
use super::color_chooser::{ColorChooser, ColorEvent};
use super::fields::{
    Choices, DISABLED_OPACITY, NumberEdited, NumberField, NumberKind, Shown, choice_field, choices,
    labelled, section, show_choice,
};
use super::menu_bar::below;
use super::toolbar::{color_on_page, described, icon, name_of_style, swatches_for, title_of};
use crate::editor::{
    EditorCommand, EditorView, Formatting, FormattingPlace, Page, Refusal, Shared,
};
use crate::files::Project;
use crate::theme::{FIELD_HEIGHT, FONT_SIZE, RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder,
    px,
};
use gpui_component::select::{SelectEvent, SelectState};
use gpui_component::tooltip::Tooltip;
use scribe_commands::Contents;
use scribe_core::edit::ParagraphValue;
use scribe_core::style::{
    LineSpacing, LineSpacingRule, MAX_INDENT, MAX_PARAGRAPH_SPACE, ParagraphChanges, ParagraphLook,
};
use scribe_core::{Alignment, ColorChoice, StyleRef};
use scribe_text::BUNDLED_SERIF;
use std::sync::Arc;

const LETTER_BUTTON: f32 = 30.0;
const ICON: f32 = 18.0;
const SMALL_ICON: f32 = 12.0;
const BELOW_A_FIELD: f32 = 34.0;
const CHIP: f32 = 16.0;
const PERCENT: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Text,
    Style,
}

impl Of {
    const fn prefix(self) -> &'static str {
        match self {
            Self::Text => "",
            Self::Style => "style-",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    Size,
    LetterSpacing,
    LineSpacing,
    SpaceBefore,
    SpaceAfter,
    IndentStart,
    IndentEnd,
    FirstLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trait {
    LineRule,
    NextParagraph,
    Alignment,
    Columns,
    StartsOn,
}

const MEASURES: [(Of, Measure); 15] = [
    (Of::Text, Measure::Size),
    (Of::Text, Measure::SpaceBefore),
    (Of::Text, Measure::SpaceAfter),
    (Of::Text, Measure::IndentStart),
    (Of::Text, Measure::IndentEnd),
    (Of::Text, Measure::FirstLine),
    (Of::Text, Measure::LineSpacing),
    (Of::Style, Measure::Size),
    (Of::Style, Measure::LetterSpacing),
    (Of::Style, Measure::LineSpacing),
    (Of::Style, Measure::SpaceBefore),
    (Of::Style, Measure::SpaceAfter),
    (Of::Style, Measure::IndentStart),
    (Of::Style, Measure::IndentEnd),
    (Of::Style, Measure::FirstLine),
];

const TRAITS: [(Of, Trait); 6] = [
    (Of::Text, Trait::LineRule),
    (Of::Style, Trait::LineRule),
    (Of::Style, Trait::NextParagraph),
    (Of::Style, Trait::Alignment),
    (Of::Style, Trait::Columns),
    (Of::Style, Trait::StartsOn),
];

const ALIGNMENTS: [Alignment; 4] = [
    Alignment::Start,
    Alignment::Center,
    Alignment::End,
    Alignment::Justify,
];

const LETTERS: [(&str, &str); 8] = [
    ("editor.format.bold", "B"),
    ("editor.format.italic", "I"),
    ("editor.format.underline", "U"),
    ("editor.format.allCaps", "AA"),
    ("editor.format.smallCaps", "Aa"),
    ("editor.format.strikethrough", "S"),
    ("editor.format.superscript", "x²"),
    ("editor.format.subscript", "x₂"),
];

const ALIGNING: [(&str, &str); 4] = [
    ("editor.align.start", "alignStart"),
    ("editor.align.center", "alignCenter"),
    ("editor.align.end", "alignEnd"),
    ("editor.align.justify", "alignJustify"),
];

const COLUMNS: [(&str, &str); 4] = [
    ("editor.columns.0", "Auto"),
    ("editor.columns.1", "1"),
    ("editor.columns.2", "2"),
    ("editor.columns.3", "3"),
];

type Flag = (
    &'static str,
    &'static str,
    fn(&ParagraphLook) -> bool,
    fn(&mut ParagraphChanges, bool),
);

const LETTERS_OF_STYLES: [Flag; 5] = [
    ("Bold", "B", |look| look.bold, |own, on| own.bold = Some(on)),
    (
        "Italic",
        "I",
        |look| look.italic,
        |own, on| own.italic = Some(on),
    ),
    (
        "Underline",
        "U",
        |look| look.underline,
        |own, on| own.underline = Some(on),
    ),
    (
        "All caps",
        "AA",
        |look| look.all_caps,
        |own, on| own.all_caps = Some(on),
    ),
    (
        "Small caps",
        "Aa",
        |look| look.small_caps,
        |own, on| own.small_caps = Some(on),
    ),
];

impl Measure {
    fn kind(self, of: Of, rule: LineSpacingRule) -> NumberKind {
        let points = |label, least, most| NumberKind {
            label,
            least,
            most,
            step: 1.0,
            decimals: 1,
            unit: "pt",
        };
        match self {
            Self::Size if of == Of::Text => points("Size", 4.0, 400.0),
            Self::Size => points("Size", 6.0, 96.0),
            Self::LetterSpacing => NumberKind {
                step: 0.1,
                ..points("Letter spacing", -5.0, 20.0)
            },
            Self::SpaceBefore => points("Space before", 0.0, MAX_PARAGRAPH_SPACE),
            Self::SpaceAfter => points("Space after", 0.0, MAX_PARAGRAPH_SPACE),
            Self::IndentStart => points("Indent before", 0.0, MAX_INDENT),
            Self::IndentEnd => points("Indent after", 0.0, MAX_INDENT),
            Self::FirstLine => points("First line", -MAX_INDENT, MAX_INDENT),
            Self::LineSpacing => {
                let [least, most] = rule.limits();
                if rule == LineSpacingRule::Proportional {
                    NumberKind {
                        label: "Proportion",
                        least: least * PERCENT,
                        most: most * PERCENT,
                        step: 5.0,
                        decimals: 0,
                        unit: "%",
                    }
                } else {
                    NumberKind {
                        step: 0.5,
                        ..points("Spacing", least, most)
                    }
                }
            }
        }
    }

    fn shown(self, look: &ParagraphLook) -> f64 {
        match self {
            Self::Size => look.font_size,
            Self::LetterSpacing => look.letter_spacing,
            Self::LineSpacing => look.line_spacing.value * factor(look.line_spacing.rule),
            Self::SpaceBefore => look.space_before,
            Self::SpaceAfter => look.space_after,
            Self::IndentStart => look.indent_start,
            Self::IndentEnd => look.indent_end,
            Self::FirstLine => look.first_line_indent,
        }
    }

    fn set_in_text(
        self,
        number: f64,
        look: &ParagraphLook,
        page: &mut Page,
    ) -> Result<(), Refusal> {
        page.set_paragraph_value(match self {
            Self::Size | Self::LetterSpacing => return page.set_text_size(number),
            Self::LineSpacing => {
                ParagraphValue::LineSpacing(number / factor(look.line_spacing.rule))
            }
            Self::SpaceBefore => ParagraphValue::SpaceBefore(number),
            Self::SpaceAfter => ParagraphValue::SpaceAfter(number),
            Self::IndentStart => ParagraphValue::IndentStart(number),
            Self::IndentEnd => ParagraphValue::IndentEnd(number),
            Self::FirstLine => ParagraphValue::FirstLineIndent(number),
        })
    }

    fn set_in_style(self, number: f64, look: &ParagraphLook, own: &mut ParagraphChanges) {
        match self {
            Self::Size => own.font_size = Some(number),
            Self::LetterSpacing => own.letter_spacing = Some(number),
            Self::LineSpacing => {
                let rule = look.line_spacing.rule;
                let value = number / factor(rule);
                own.line_spacing = Some(LineSpacing { rule, value });
            }
            Self::SpaceBefore => own.space_before = Some(number),
            Self::SpaceAfter => own.space_after = Some(number),
            Self::IndentStart => own.indent_start = Some(number),
            Self::IndentEnd => own.indent_end = Some(number),
            Self::FirstLine => own.first_line_indent = Some(number),
        }
    }
}

fn factor(rule: LineSpacingRule) -> f64 {
    if rule == LineSpacingRule::Proportional {
        PERCENT
    } else {
        1.0
    }
}

impl Trait {
    const fn label(self) -> &'static str {
        match self {
            Self::LineRule => "Line spacing",
            Self::NextParagraph => "Next paragraph",
            Self::Alignment => "Alignment",
            Self::Columns => "Columns",
            Self::StartsOn => "Starts on",
        }
    }

    const fn labels(self) -> &'static [&'static str] {
        match self {
            Self::LineRule => &["Proportional", "At least", "Exactly", "Leading"],
            Self::NextParagraph => &["On any page", "On the same page"],
            Self::Alignment => &["Left", "Centre", "Right", "Justified"],
            Self::Columns => &["As in the page setup", "One (full width)", "Two", "Three"],
            Self::StartsOn => &["The same page", "A new page"],
        }
    }

    fn chosen(self, look: &ParagraphLook) -> usize {
        match self {
            Self::LineRule => {
                let mut rules = LineSpacingRule::ALL.iter();
                rules.position(|rule| *rule == look.line_spacing.rule)
            }
            Self::Alignment => {
                let mut alignments = ALIGNMENTS.iter();
                alignments.position(|one| *one == look.alignment.shown())
            }
            Self::NextParagraph => Some(look.keep_with_next.into()),
            Self::Columns => Some(look.columns.into()),
            Self::StartsOn => Some(look.starts_page.into()),
        }
        .unwrap_or(0)
    }

    fn set_in_style(self, index: usize, look: &ParagraphLook, own: &mut ParagraphChanges) {
        match self {
            Self::LineRule => {
                let rule = LineSpacingRule::ALL[index];
                if rule != look.line_spacing.rule {
                    own.line_spacing = Some(LineSpacing::starting(rule, look.font_size));
                }
            }
            Self::NextParagraph => own.keep_with_next = Some(index == 1),
            Self::Alignment => own.alignment = Some(ALIGNMENTS[index]),
            Self::Columns => own.columns = u8::try_from(index).ok(),
            Self::StartsOn => own.starts_page = Some(index == 1),
        }
    }
}

enum Popup {
    Fonts(Of, Entity<Chooser>),
    Colors(Contents, Entity<ColorChooser>),
}

struct OpenPopup {
    popup: Popup,
    _answer: Subscription,
}

pub struct TextForm {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    style: StyleRef,
    paragraph: Option<ParagraphLook>,
    formatting: Option<Formatting>,
    has_selection: bool,
    has_own_values: bool,
    seen: Option<(Option<FormattingPlace>, u64, bool)>,
    numbers: Vec<Entity<NumberField>>,
    traits: Vec<Entity<SelectState<Choices>>>,
    fonts: [FocusHandle; 2],
    clear: [FocusHandle; 2],
    open: Option<OpenPopup>,
    _changes: Vec<Subscription>,
}

impl TextForm {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let usual = ParagraphLook::default();
        let mut changes = Vec::new();
        let mut numbers = Vec::new();
        for (of, measure) in MEASURES {
            let kind = measure.kind(of, usual.line_spacing.rule);
            let number = measure.shown(&usual);
            let field =
                cx.new(|cx| NumberField::new(kind, number, window, cx).in_place(of.prefix()));
            changes.push(cx.subscribe_in(
                &field,
                window,
                move |form, _, edited: &NumberEdited, window, cx| {
                    form.set_number(of, measure, edited.0, window, cx);
                },
            ));
            numbers.push(field);
        }
        let mut traits = Vec::new();
        for (of, one) in TRAITS {
            let select = choices(one.labels(), one.chosen(&usual), window, cx);
            changes.push(
                cx.subscribe_in(&select, window, move |form, _, event, window, cx| {
                    if let SelectEvent::Confirm(Some(index)) = event {
                        form.choose(of, one, *index, window, cx);
                    }
                }),
            );
            traits.push(select);
        }
        Self {
            project,
            view: None,
            style: StyleRef::Body,
            paragraph: None,
            formatting: None,
            has_selection: false,
            has_own_values: false,
            seen: None,
            numbers,
            traits,
            fonts: [(); 2].map(|()| cx.focus_handle().tab_stop(true)),
            clear: [(); 2].map(|()| cx.focus_handle()),
            open: None,
            _changes: changes,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let of = if self.view.is_some() {
            Of::Text
        } else {
            Of::Style
        };
        window.focus(&self.fonts[of as usize], cx);
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let can_change_styles = self.project.read(cx).can_change_look();
        let place = view
            .as_ref()
            .map(|view| view.read(cx).page().formatting_place());
        let styles = self.project.read(cx).resolved_styles().generation();
        let seen = Some((place, styles, can_change_styles));
        if self.seen == seen {
            return;
        }
        self.seen = seen;
        self.view = view;
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        self.style = page.map(Page::displayed_style).unwrap_or_default();
        self.paragraph = page.and_then(Page::paragraph_look);
        self.has_own_values = page.is_some_and(Page::has_own_paragraph_values);
        self.has_selection = page.is_some_and(|page| !page.selection().is_empty());
        self.formatting = page.map(Page::formatting);
        let styled = self.look_of(Of::Style, cx);
        let own = self.look_of(Of::Text, cx);
        for ((of, measure), field) in MEASURES.into_iter().zip(&self.numbers) {
            let look = if of == Of::Text { &own } else { &styled };
            let mut shown = Shown::number(measure.shown(look));
            if (of, measure) == (Of::Text, Measure::Size) {
                let formatting = self.formatting.as_ref();
                shown = match formatting.map(|now| now.size) {
                    Some(Some(size)) => Shown::number(size),
                    _ => Shown::mixed(look.font_size),
                };
            }
            let kind = measure.kind(of, look.line_spacing.rule);
            let is_enabled = of == Of::Text || can_change_styles;
            field.update(cx, |field, cx| {
                field.show_as(kind, shown, is_enabled, window, cx);
            });
        }
        for ((of, one), select) in TRAITS.into_iter().zip(&self.traits) {
            let look = if of == Of::Text { &own } else { &styled };
            show_choice(select, one.chosen(look), window, cx);
        }
        cx.notify();
    }

    pub fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for index in 0..MEASURES.len() {
            let (of, measure) = MEASURES[index];
            let number = self.numbers[index].read(cx).unaccepted(cx);
            if let Some(number) = number {
                self.set_number(of, measure, number, window, cx);
            }
        }
    }

    fn look_of(&self, of: Of, cx: &App) -> ParagraphLook {
        let styled = || {
            let project = self.project.read(cx);
            project.resolved_styles().paragraph(self.style).clone()
        };
        match (of, &self.paragraph) {
            (Of::Text, Some(paragraph)) => paragraph.clone(),
            _ => styled(),
        }
    }

    fn change_text(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Page) -> Result<(), Refusal>,
    ) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.format(window, cx, change));
        }
    }

    fn change_style(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut ParagraphChanges)) {
        let style = self.style;
        self.project.update(cx, |project, cx| {
            project.change_styles(
                |styles| {
                    let own = styles.paragraphs.changes(style).cloned();
                    let mut own = own.unwrap_or_default();
                    change(&mut own);
                    styles.paragraphs.set_changes(style, own);
                },
                cx,
            );
        });
    }

    fn set_number(
        &mut self,
        of: Of,
        measure: Measure,
        number: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let look = self.look_of(of, cx);
        match of {
            Of::Text => {
                self.change_text(window, cx, |page| measure.set_in_text(number, &look, page));
            }
            Of::Style => self.change_style(cx, |own| measure.set_in_style(number, &look, own)),
        }
    }

    fn choose(
        &mut self,
        of: Of,
        one: Trait,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let look = self.look_of(of, cx);
        match of {
            Of::Text => self.change_text(window, cx, |page| {
                let rule = LineSpacingRule::ALL[index];
                page.set_paragraph_value(ParagraphValue::LineSpacingRule(rule))
            }),
            Of::Style => self.change_style(cx, |own| one.set_in_style(index, &look, own)),
        }
    }

    fn close_popup(&mut self, focus: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        window.focus(focus, cx);
        cx.notify();
    }

    fn switch_fonts(&mut self, of: Of, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.fonts[of as usize].clone();
        let is_open =
            |open: &OpenPopup| matches!(open.popup, Popup::Fonts(shown, _) if shown == of);
        if self.open.as_ref().is_some_and(is_open) {
            return self.close_popup(&focus, window, cx);
        }
        let styled = self.look_of(Of::Style, cx).font_family;
        let current = match (of, &self.formatting) {
            (Of::Text, Some(formatting)) => (
                formatting.font.clone(),
                Arc::clone(&formatting.font_of_style),
            ),
            _ => (Some(Arc::clone(&styled)), styled),
        };
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let offer = FontOffer::of(self.project.read(cx), page, current);
        let chooser = cx.new(|cx| Chooser::fonts(offer, window, cx));
        window.focus(&chooser.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&chooser, window, move |form, _, event, window, cx| {
            form.close_popup(&focus, window, cx);
            let ChooserEvent::Picked(Picked::Font(family)) = event else {
                return;
            };
            match of {
                Of::Text => form.change_text(window, cx, |page| page.set_font(family)),
                Of::Style => {
                    form.change_style(cx, |own| own.font_family = Some(Arc::clone(family)));
                }
            }
        });
        self.open = Some(OpenPopup {
            popup: Popup::Fonts(of, chooser),
            _answer: answer,
        });
        cx.notify();
    }

    fn color(&self, contents: Contents) -> Shared<ColorChoice> {
        let formatting = self.formatting.as_ref();
        formatting.map_or(Shared::None, |now| match contents {
            Contents::Highlights => now.highlight,
            _ => now.color,
        })
    }

    fn switch_colors(&mut self, contents: Contents, window: &mut Window, cx: &mut Context<Self>) {
        let before = window.focused(cx);
        let is_open =
            |open: &OpenPopup| matches!(open.popup, Popup::Colors(shown, _) if shown == contents);
        if self.open.as_ref().is_some_and(is_open) {
            self.open = None;
            return cx.notify();
        }
        let current = match self.color(contents) {
            Shared::Every(choice) => Some(choice),
            _ => None,
        };
        let (title, swatches) = swatches_for(contents, cx);
        let colors = cx.new(|cx| ColorChooser::new(title, swatches, current, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, move |form, _, event, window, cx| {
            if let Some(before) = &before {
                form.close_popup(before, window, cx);
            }
            form.open = None;
            if let ColorEvent::Picked(color) = event {
                form.change_text(window, cx, |page| match contents {
                    Contents::Highlights => page.set_highlight(*color),
                    _ => page.set_color(*color),
                });
            }
        });
        self.open = Some(OpenPopup {
            popup: Popup::Colors(contents, colors),
            _answer: answer,
        });
        cx.notify();
    }

    fn number(&self, of: Of, measure: Measure, cx: &App) -> AnyElement {
        let at = MEASURES.iter().position(|one| *one == (of, measure));
        let field = self.numbers[at.unwrap_or(0)].clone();
        let label = field.read(cx).label();
        labelled(label, field, cx)
    }

    fn list(&self, of: Of, one: Trait, cx: &App) -> AnyElement {
        let at = TRAITS.iter().position(|listed| *listed == (of, one));
        let select = &self.traits[at.unwrap_or(0)];
        let is_enabled = of == Of::Text || self.project.read(cx).can_change_look();
        labelled(
            one.label(),
            choice_field(select, of.prefix(), one.label(), is_enabled, cx),
            cx,
        )
    }

    fn font(&self, of: Of, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let family = match (of, &self.formatting) {
            (Of::Text, Some(formatting)) => formatting.font.clone(),
            _ => Some(self.look_of(Of::Style, cx).font_family),
        };
        let popup = self.open.as_ref().and_then(|open| match &open.popup {
            Popup::Fonts(shown, chooser) if *shown == of => {
                Some(below(BELOW_A_FIELD, chooser.clone()))
            }
            _ => None,
        });
        let is_mixed = family.is_none();
        let text = family
            .clone()
            .map_or("Mixed fonts".into(), SharedString::from);
        let id = match of {
            Of::Text => "font-of-text",
            Of::Style => "font-of-style",
        };
        let field = div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Button)
            .aria_label(format!("Font: {text}"))
            .aria_expanded(popup.is_some())
            .track_focus(&self.fonts[of as usize])
            .relative()
            .w_full()
            .h(FIELD_HEIGHT)
            .px(px(9.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.control)
            .focus(|style| style.border_color(theme.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(is_mixed, |shown| shown.text_color(theme.muted))
                    .when_some(family, Styled::font_family)
                    .child(text),
            )
            .child(icon("chevronDown", SMALL_ICON, theme.muted))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |form, _, window, cx| form.switch_fonts(of, window, cx)))
            .children(popup);
        labelled("Font", field, cx)
    }

    fn colors(
        &self,
        contents: Contents,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let (shown, text) = match self.color(contents) {
            Shared::Every(choice) => (
                Some(color_on_page(contents, choice, cx)),
                choice.text().into_owned(),
            ),
            Shared::Mixed => (None, "Mixed".into()),
            Shared::None if contents == Contents::Highlights => (None, "No highlight".into()),
            Shared::None => (None, "Automatic".into()),
        };
        let popup = self.open.as_ref().and_then(|open| match &open.popup {
            Popup::Colors(open, colors) if *open == contents => {
                Some(below(BELOW_A_FIELD, colors.clone()))
            }
            _ => None,
        });
        let field = div()
            .id(label)
            .debug_selector(move || format!("field-{label}"))
            .role(Role::Button)
            .aria_label(format!("{label}: {text}"))
            .aria_expanded(popup.is_some())
            .tab_index(0)
            .relative()
            .w_full()
            .h(FIELD_HEIGHT)
            .px(px(9.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.control)
            .focus(|style| style.border_color(theme.accent))
            .child(
                div()
                    .size(px(CHIP))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(theme.muted)
                    .when_some(shown, Styled::bg),
            )
            .child(div().flex_1().child(text))
            .child(icon("chevronDown", SMALL_ICON, theme.muted))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |form, _, window, cx| {
                form.switch_colors(contents, window, cx);
            }))
            .children(popup);
        labelled(label, field, cx)
    }

    fn switch(
        id: String,
        hint: String,
        face: AnyElement,
        is_on: bool,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let selector = id.clone();
        div()
            .id(SharedString::from(id))
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(hint.clone())
            .aria_toggled(Toggled::from(is_on))
            .tab_index(0)
            .min_w(px(LETTER_BUTTON))
            .h(px(LETTER_BUTTON))
            .px(px(4.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .map(|button| {
                if is_on {
                    button.bg(theme.accent_soft).text_color(theme.accent)
                } else {
                    button.hover(|style| style.bg(theme.hover))
                }
            })
            .child(face)
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |form, _, window, cx| act(form, window, cx)))
            .into_any_element()
    }

    fn command_switch(
        &self,
        id: &'static str,
        face: AnyElement,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let command = EditorCommand::called(id)?;
        let formatting = self.formatting.as_ref();
        let is_on = formatting.is_some_and(|now| now.is_on(command));
        let hint = described(title_of(id), id, cx);
        let act = move |form: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            form.change_text(window, cx, |page| page.run(command));
        };
        Some(Self::switch(
            format!("text-{id}"),
            hint,
            face,
            is_on,
            act,
            cx,
        ))
    }

    fn switches(
        &self,
        label: &'static str,
        commands: &[(&'static str, &'static str)],
        face: impl Fn(&'static str, &Theme) -> AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let mut shown = Vec::new();
        for (id, name) in commands {
            shown.extend(self.command_switch(id, face(name, &theme), cx));
        }
        labelled(label, in_a_row(shown), cx)
    }

    fn letters_of_style(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look_of(Of::Style, cx);
        let mut shown = Vec::new();
        for (name, text, is_on, set) in LETTERS_OF_STYLES {
            let is_on = is_on(&look);
            let act = move |form: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                form.change_style(cx, |own| set(own, !is_on));
            };
            let id = format!("style-{name}");
            shown.push(Self::switch(id, name.into(), letters(text), is_on, act, cx));
        }
        labelled("Letters", in_a_row(shown), cx)
    }

    fn clearing(
        &self,
        index: usize,
        label: &'static str,
        command: EditorCommand,
        is_enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = button(("clear", index), label, &self.clear[index], cx);
        if is_enabled {
            shown
                .on_click(cx.listener(move |form, _, window, cx| {
                    form.change_text(window, cx, |page| page.run(command));
                }))
                .into_any_element()
        } else {
            shown.opacity(DISABLED_OPACITY).into_any_element()
        }
    }

    fn text_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let title = if self.has_selection {
            "SELECTED TEXT"
        } else {
            "TEXT TYPED AT THE CURSOR"
        };
        let icons =
            |name: &'static str, theme: &Theme| icon(name, ICON, theme.text).into_any_element();
        let has_own = self
            .formatting
            .as_ref()
            .is_some_and(|now| now.has_own_marks);
        vec![
            section(title, cx),
            self.font(Of::Text, cx),
            self.number(Of::Text, Measure::Size, cx),
            self.switches("Letters", &LETTERS, |text, _| letters(text), cx),
            self.colors(Contents::TextColors, "Colour", cx),
            self.colors(Contents::Highlights, "Highlight", cx),
            self.switches("Alignment", &ALIGNING, icons, cx),
            self.switches("Columns", &COLUMNS, |text, _| text.into_any_element(), cx),
            self.clearing(
                0,
                "Clear formatting",
                EditorCommand::ClearFormatting,
                has_own,
                cx,
            ),
            section("PARAGRAPH", cx),
            self.number(Of::Text, Measure::SpaceBefore, cx),
            self.number(Of::Text, Measure::SpaceAfter, cx),
            self.number(Of::Text, Measure::IndentStart, cx),
            self.number(Of::Text, Measure::IndentEnd, cx),
            self.number(Of::Text, Measure::FirstLine, cx),
            self.list(Of::Text, Trait::LineRule, cx),
            self.number(Of::Text, Measure::LineSpacing, cx),
            self.switches(
                "Next paragraph",
                &[("editor.paragraph.keepWithNext", "On the same page")],
                |text, _| text.into_any_element(),
                cx,
            ),
            self.clearing(
                1,
                "As in the style",
                EditorCommand::ClearParagraphFormat,
                self.has_own_values,
                cx,
            ),
        ]
    }

    fn style_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let name = name_of_style(self.project.read(cx), self.style);
        let title = format!("STYLE: {}", name.to_uppercase());
        let theme = Theme::of(cx);
        vec![
            section(title, cx),
            div()
                .text_size(SMALL_FONT_SIZE)
                .text_color(theme.muted)
                .child("Changes every paragraph in this style, in all chapters.")
                .into_any_element(),
            self.font(Of::Style, cx),
            self.number(Of::Style, Measure::Size, cx),
            self.number(Of::Style, Measure::LetterSpacing, cx),
            self.letters_of_style(cx),
            self.list(Of::Style, Trait::LineRule, cx),
            self.number(Of::Style, Measure::LineSpacing, cx),
            self.number(Of::Style, Measure::SpaceBefore, cx),
            self.number(Of::Style, Measure::SpaceAfter, cx),
            self.number(Of::Style, Measure::IndentStart, cx),
            self.number(Of::Style, Measure::IndentEnd, cx),
            self.number(Of::Style, Measure::FirstLine, cx),
            self.list(Of::Style, Trait::NextParagraph, cx),
            self.list(Of::Style, Trait::Alignment, cx),
            self.list(Of::Style, Trait::Columns, cx),
            self.list(Of::Style, Trait::StartsOn, cx),
        ]
    }
}

fn in_a_row(content: Vec<AnyElement>) -> impl IntoElement {
    div().flex().flex_wrap().gap(px(4.0)).children(content)
}

fn letters(text: &'static str) -> AnyElement {
    div()
        .font_family(BUNDLED_SERIF)
        .text_size(px(15.0))
        .map(|face| match text {
            "B" => face.font_weight(FontWeight::BOLD),
            "I" => face.italic(),
            "U" => face.underline(),
            "S" => face.line_through(),
            _ => face,
        })
        .child(text)
        .into_any_element()
}

impl Render for TextForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        if self.view.is_some() {
            rows = self.text_rows(cx);
        }
        rows.extend(self.style_rows(cx));
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .text_size(FONT_SIZE)
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_measure_and_trait_of_the_form_reaches_the_style() {
        for rule in LineSpacingRule::ALL {
            let look = ParagraphLook {
                line_spacing: LineSpacing::starting(rule, 12.0),
                ..ParagraphLook::default()
            };
            for (_, measure) in MEASURES.iter().filter(|(of, _)| *of == Of::Style) {
                let most = measure.kind(Of::Style, rule).most;
                let mut own = ParagraphChanges::default();
                measure.set_in_style(most, &look, &mut own);
                let mut styles = scribe_core::style::Styles::default();
                let mut changes = own;
                changes.line_spacing = changes.line_spacing.or(Some(look.line_spacing));
                styles.paragraphs.set_changes(StyleRef::Body, changes);
                let shown = styles.paragraphs.look(StyleRef::Body).unwrap();
                assert_eq!(measure.shown(&shown), most, "{measure:?} {rule:?}");
            }
        }
        for (_, one) in TRAITS {
            for index in 0..one.labels().len() {
                let mut own = ParagraphChanges::default();
                let mut styles = scribe_core::style::Styles::default();
                one.set_in_style(index, &ParagraphLook::default(), &mut own);
                styles.paragraphs.set_changes(StyleRef::Body, own);
                let shown = styles.paragraphs.look(StyleRef::Body).unwrap();
                assert_eq!(one.chosen(&shown), index, "{one:?}");
            }
        }
    }
}
