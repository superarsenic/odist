use super::box_choices::{BoxColor, box_color_swatches, name_of_box};
use super::button::button;
use super::character_choices::name_of_character_style;
use super::chooser::{Chooser, ChooserEvent, FontOffer, Picked};
use super::color_chooser::{ColorChooser, ColorEvent};
use super::fields::{
    Choices, DISABLED_OPACITY, NumberEdited, NumberField, NumberKind, Shown, choice_field, choices,
    labelled, named_choices, section, show_choice,
};
use super::menu_bar::below;
use super::paragraph_fields::{
    BELOW_A_FIELD, MIXED_FONTS, Measure, Trait, color_field, factor, font_field, in_a_row, letters,
    switch_button,
};
use super::style_form::{StyleForm, StylePlace};
use super::toolbar::{color_on_page, described, icon, name_of_style, swatches_for, title_of};
use crate::editor::{
    BoxCommand, EditorCommand, EditorView, Formatting, FormattingPlace, Page, Refusal, Shared,
};
use crate::files::Project;
use crate::theme::{FONT_SIZE, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    div, px,
};
use gpui_base::A11yDisabledExt;
use gpui_component::select::{SelectEvent, SelectState};
use scribe_commands::Contents;
use scribe_core::edit::ParagraphValue;
use scribe_core::style::{BoxStyleRef, LineSpacingRule, ParagraphLook};
use scribe_core::{CharacterStyleRef, ColorChoice};
use std::sync::Arc;

const ICON: f32 = 18.0;
const SIZES_OF_TEXT: [f64; 2] = [4.0, 400.0];

const MEASURES: [Measure; 7] = [
    Measure::Size,
    Measure::SpaceBefore,
    Measure::SpaceAfter,
    Measure::IndentStart,
    Measure::IndentEnd,
    Measure::FirstLine,
    Measure::LineSpacing,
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

fn kind_in_text(measure: Measure, rule: LineSpacingRule) -> NumberKind {
    let kind = measure.kind(rule);
    if measure == Measure::Size {
        let [least, most] = SIZES_OF_TEXT;
        NumberKind {
            least,
            most,
            ..kind
        }
    } else {
        kind
    }
}

fn set_in_text(
    measure: Measure,
    number: f64,
    look: &ParagraphLook,
    page: &mut Page,
) -> Result<(), Refusal> {
    page.set_paragraph_value(match measure {
        Measure::Size | Measure::LetterSpacing => return page.set_text_size(number),
        Measure::LineSpacing => {
            ParagraphValue::LineSpacing(number / factor(look.line_spacing.rule))
        }
        Measure::SpaceBefore => ParagraphValue::SpaceBefore(number),
        Measure::SpaceAfter => ParagraphValue::SpaceAfter(number),
        Measure::IndentStart => ParagraphValue::IndentStart(number),
        Measure::IndentEnd => ParagraphValue::IndentEnd(number),
        Measure::FirstLine => ParagraphValue::FirstLineIndent(number),
    })
}

enum Popup {
    Fonts(Entity<Chooser>),
    Colors(Contents, Entity<ColorChooser>),
    BoxColor(Entity<ColorChooser>),
}

struct OpenPopup {
    popup: Popup,
    _answer: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylesWanted {
    All,
    OfBoxes,
}

struct StyleOffer<T> {
    styles: Vec<T>,
    names: Vec<String>,
    select: Entity<SelectState<Choices>>,
    _change: Subscription,
}

pub struct TextForm {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    style: Entity<StyleForm>,
    paragraph: ParagraphLook,
    formatting: Option<Formatting>,
    has_selection: bool,
    has_own_values: bool,
    seen: Option<FormattingPlace>,
    numbers: Vec<Entity<NumberField>>,
    line_rule: Entity<SelectState<Choices>>,
    font: FocusHandle,
    buttons: [FocusHandle; 4],
    characters: Option<StyleOffer<Shared<CharacterStyleRef>>>,
    boxes: Option<StyleOffer<BoxStyleRef>>,
    open: Option<OpenPopup>,
    _changes: Vec<Subscription>,
}

impl EventEmitter<StylesWanted> for TextForm {}

impl TextForm {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let usual = ParagraphLook::default();
        let mut changes = Vec::new();
        let mut numbers = Vec::new();
        for measure in MEASURES {
            let kind = kind_in_text(measure, usual.line_spacing.rule);
            let number = measure.shown(&usual);
            let field = cx.new(|cx| NumberField::new(kind, number, window, cx));
            changes.push(cx.subscribe_in(
                &field,
                window,
                move |form, _, edited: &NumberEdited, window, cx| {
                    form.set_number(measure, edited.0, window, cx);
                },
            ));
            numbers.push(field);
        }
        let rule = Trait::LineRule;
        let line_rule = choices(rule.labels(), rule.chosen(&usual), window, cx);
        changes.push(
            cx.subscribe_in(&line_rule, window, |form, _, event, window, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    let rule = ParagraphValue::LineSpacingRule(LineSpacingRule::ALL[*index]);
                    form.change_text(window, cx, |page| page.set_paragraph_value(rule));
                }
            }),
        );
        let style = cx.new(|cx| StyleForm::new(project.clone(), StylePlace::Panel, window, cx));
        Self {
            project,
            view: None,
            style,
            paragraph: usual,
            formatting: None,
            has_selection: false,
            has_own_values: false,
            seen: None,
            numbers,
            line_rule,
            font: cx.focus_handle().tab_stop(true),
            buttons: [(); 4].map(|()| cx.focus_handle()),
            characters: None,
            boxes: None,
            open: None,
            _changes: changes,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if self.view.is_some() {
            window.focus(&self.font, cx);
        } else {
            window.focus(&self.style.focus_handle(cx), cx);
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
        let style = page.map(Page::displayed_style).unwrap_or_default();
        self.style.update(cx, |form, cx| {
            form.follow(view.clone(), style, window, cx);
        });
        if self.view == view && self.seen == place {
            return;
        }
        self.seen = place;
        self.view = view;
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        self.paragraph = page.and_then(Page::paragraph_look).unwrap_or_default();
        self.has_own_values = page.is_some_and(Page::has_own_paragraph_values);
        self.has_selection = page.is_some_and(|page| !page.selection().is_empty());
        self.formatting = page.map(Page::formatting);
        for (measure, field) in MEASURES.into_iter().zip(&self.numbers) {
            let mut shown = Shown::number(measure.shown(&self.paragraph));
            if measure == Measure::Size {
                let size = self.formatting.as_ref().and_then(|now| now.size);
                shown = size.map_or(Shown::mixed(self.paragraph.font_size), Shown::number);
            }
            let kind = kind_in_text(measure, self.paragraph.line_spacing.rule);
            field.update(cx, |field, cx| {
                field.show_as(kind, shown, true, window, cx);
            });
        }
        let rule = Trait::LineRule.chosen(&self.paragraph);
        show_choice(&self.line_rule, rule, window, cx);
        self.follow_characters(window, cx);
        self.follow_box(window, cx);
        cx.notify();
    }

    fn follow_characters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(formatting) = &self.formatting else {
            self.characters = None;
            return;
        };
        let current = formatting.character;
        let project = self.project.read(cx);
        let styles = project.styles().characters.keys().map(Shared::Every);
        let mixed = (current == Shared::Mixed).then_some(Shared::Mixed);
        let styles = std::iter::once(Shared::None).chain(styles).chain(mixed);
        let styles: Vec<_> = styles.collect();
        let name = |style: &Shared<_>| match style {
            Shared::None => "None".to_owned(),
            Shared::Mixed => "Mixed".to_owned(),
            Shared::Every(style) => name_of_character_style(project, *style),
        };
        let names: Vec<_> = styles.iter().map(name).collect();
        let chosen = styles.iter().position(|style| *style == current);
        let chosen = chosen.unwrap_or(0);
        let known = self.characters.as_ref();
        if let Some(known) = known.filter(|known| known.styles == styles && known.names == names) {
            show_choice(&known.select, chosen, window, cx);
            return;
        }
        let select = named_choices(names.clone(), chosen, window, cx);
        let change = cx.subscribe_in(&select, window, |form, _, event, window, cx| {
            if let SelectEvent::Confirm(Some(index)) = event {
                form.choose_characters(*index, window, cx);
            }
        });
        self.characters = Some(StyleOffer {
            styles,
            names,
            select,
            _change: change,
        });
    }

    fn choose_characters(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let offered = self.characters.as_ref();
        let chosen = offered.and_then(|offered| offered.styles.get(index).copied());
        let style = match chosen {
            Some(Shared::Every(style)) => Some(style),
            Some(Shared::None) => None,
            Some(Shared::Mixed) | None => return,
        };
        self.change_text(window, cx, |page| page.set_character_style(style));
    }

    fn follow_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let Some(style) = page.and_then(Page::box_style) else {
            self.boxes = None;
            return;
        };
        let project = self.project.read(cx);
        let styles: Vec<_> = project.styles().boxes.keys().collect();
        let names: Vec<_> = styles
            .iter()
            .map(|key| name_of_box(project, *key))
            .collect();
        let chosen = styles.iter().position(|key| *key == style).unwrap_or(0);
        let known = self.boxes.as_ref();
        if let Some(known) = known.filter(|known| known.styles == styles && known.names == names) {
            show_choice(&known.select, chosen, window, cx);
            return;
        }
        let select = named_choices(names.clone(), chosen, window, cx);
        let change = cx.subscribe_in(&select, window, |form, _, event, window, cx| {
            if let SelectEvent::Confirm(Some(index)) = event {
                form.choose_box(*index, window, cx);
            }
        });
        self.boxes = Some(StyleOffer {
            styles,
            names,
            select,
            _change: change,
        });
    }

    fn choose_box(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let boxes = self.boxes.as_ref();
        let Some(style) = boxes.and_then(|boxes| boxes.styles.get(index).copied()) else {
            return;
        };
        self.change_text(window, cx, |page| {
            if page.box_style() == Some(style) {
                return Ok(());
            }
            page.run(EditorCommand::Box(BoxCommand::Toggle(style)))
        });
    }

    pub fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (measure, field) in MEASURES.into_iter().zip(self.numbers.clone()) {
            let number = field.read(cx).unaccepted(cx);
            if let Some(number) = number {
                self.set_number(measure, number, window, cx);
            }
        }
        self.style.update(cx, |style, cx| style.accept_typed(cx));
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

    fn set_number(
        &self,
        measure: Measure,
        number: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let look = &self.paragraph;
        self.change_text(window, cx, |page| set_in_text(measure, number, look, page));
    }

    fn close_popup(&mut self, focus: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        window.focus(focus, cx);
        cx.notify();
    }

    fn switch_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.font.clone();
        let is_open = |open: &OpenPopup| matches!(open.popup, Popup::Fonts(_));
        if self.open.as_ref().is_some_and(is_open) {
            return self.close_popup(&focus, window, cx);
        }
        let Some(formatting) = &self.formatting else {
            return;
        };
        let current = (
            formatting.font.clone(),
            Arc::clone(&formatting.font_of_style),
        );
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let offer = FontOffer::of(self.project.read(cx), page, current);
        let chooser = cx.new(|cx| Chooser::fonts(offer, window, cx));
        window.focus(&chooser.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&chooser, window, move |form, _, event, window, cx| {
            form.close_popup(&focus, window, cx);
            if let ChooserEvent::Picked(Picked::Font(family)) = event {
                form.change_text(window, cx, |page| page.set_font(family));
            }
        });
        self.open = Some(OpenPopup {
            popup: Popup::Fonts(chooser),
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
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let (title, swatches) = swatches_for(contents, has_pages, cx);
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

    fn own_color_of_box(&self, cx: &App) -> Option<ColorChoice> {
        let view = self.view.as_ref()?;
        view.read(cx).page().box_color()
    }

    fn switch_box_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = window.focused(cx);
        let is_open = |open: &OpenPopup| matches!(open.popup, Popup::BoxColor(_));
        if self.open.as_ref().is_some_and(is_open) {
            self.open = None;
            return cx.notify();
        }
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let color = BoxColor::OfOneBox;
        let swatches = box_color_swatches(color, has_pages, cx);
        let current = self.own_color_of_box(cx);
        let colors = cx.new(|cx| ColorChooser::new(color.label(), swatches, current, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, move |form, _, event, window, cx| {
            if let Some(before) = &before {
                form.close_popup(before, window, cx);
            }
            form.open = None;
            if let ColorEvent::Picked(color) = event {
                let command = EditorCommand::Box(BoxCommand::Color(*color));
                form.change_text(window, cx, |page| page.run(command));
            }
        });
        self.open = Some(OpenPopup {
            popup: Popup::BoxColor(colors),
            _answer: answer,
        });
        cx.notify();
    }

    fn box_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(boxes) = &self.boxes else {
            return Vec::new();
        };
        let color = BoxColor::OfOneBox;
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let own = self.own_color_of_box(cx);
        let shown = own.map(|own| color.on_page(own, has_pages, cx));
        let text = own.map_or_else(|| color.without().to_owned(), |own| own.text().into_owned());
        let popup = self.open.as_ref().and_then(|open| match &open.popup {
            Popup::BoxColor(colors) => {
                Some(below(BELOW_A_FIELD, colors.clone()).into_any_element())
            }
            _ => None,
        });
        let own = color_field(color.label(), shown, text, popup, cx)
            .on_click(cx.listener(|form, _, window, cx| form.switch_box_colors(window, cx)))
            .a11y_disabled(false);
        let style = choice_field(&boxes.select, "", "Box style", true, cx);
        let mut rows = vec![
            section("BOX", cx),
            labelled("Box style", style, cx),
            labelled(color.label(), own, cx),
        ];
        if self.project.read(cx).can_change_look() {
            let edit = button("box-styles", "Edit box styles…", &self.buttons[3], cx)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(StylesWanted::OfBoxes)))
                .a11y_disabled(false);
            rows.push(div().flex().child(edit).into_any_element());
        }
        rows
    }

    fn number(&self, measure: Measure, cx: &App) -> AnyElement {
        let at = MEASURES.iter().position(|one| *one == measure);
        let field = self.numbers[at.unwrap_or(0)].clone();
        let label = field.read(cx).label();
        labelled(label, field, cx)
    }

    fn characters(&self, cx: &App) -> Option<AnyElement> {
        let label = "Character style";
        let offered = self.characters.as_ref()?;
        let field = choice_field(&offered.select, "", label, true, cx);
        Some(labelled(label, field, cx))
    }

    fn line_rule(&self, cx: &App) -> AnyElement {
        let label = Trait::LineRule.label();
        labelled(
            label,
            choice_field(&self.line_rule, "", label, true, cx),
            cx,
        )
    }

    fn font(&self, cx: &mut Context<Self>) -> AnyElement {
        let family = self.formatting.as_ref().and_then(|now| now.font.clone());
        let popup = self.open.as_ref().and_then(|open| match &open.popup {
            Popup::Fonts(chooser) => Some(below(BELOW_A_FIELD, chooser.clone())),
            _ => None,
        });
        let popup = popup.map(IntoElement::into_any_element);
        let field = font_field(
            "font-of-text".into(),
            &self.font,
            (family, MIXED_FONTS),
            popup,
            cx,
        )
        .on_click(cx.listener(|form, _, window, cx| form.switch_fonts(window, cx)))
        .a11y_disabled(false);
        labelled("Font", field, cx)
    }

    fn colors(
        &self,
        contents: Contents,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let (shown, text) = match self.color(contents) {
            Shared::Every(choice) => (
                Some(color_on_page(contents, choice, has_pages, cx)),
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
        let field = color_field(label, shown, text, popup, cx)
            .on_click(cx.listener(move |form, _, window, cx| {
                form.switch_colors(contents, window, cx);
            }))
            .a11y_disabled(false);
        labelled(label, field, cx)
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
        let switch = switch_button(format!("text-{id}"), hint, is_on, cx)
            .child(face)
            .on_click(cx.listener(move |form, _, window, cx| {
                form.change_text(window, cx, |page| page.run(command));
            }))
            .a11y_disabled(false);
        Some(switch.into_any_element())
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

    fn clearing(
        &self,
        index: usize,
        label: &'static str,
        command: EditorCommand,
        is_enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = button(("clear", index), label, &self.buttons[index], cx);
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
        let mut rows = vec![section(title, cx)];
        rows.extend(self.characters(cx));
        rows.extend([
            self.font(cx),
            self.number(Measure::Size, cx),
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
            self.number(Measure::SpaceBefore, cx),
            self.number(Measure::SpaceAfter, cx),
            self.number(Measure::IndentStart, cx),
            self.number(Measure::IndentEnd, cx),
            self.number(Measure::FirstLine, cx),
            self.line_rule(cx),
            self.number(Measure::LineSpacing, cx),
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
        ]);
        rows
    }

    fn style_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let style = self.style.read(cx).style();
        let name = name_of_style(self.project.read(cx), style);
        let title = format!("STYLE: {}", name.to_uppercase());
        let theme = Theme::of(cx);
        let mut rows = vec![
            section(title, cx),
            div()
                .text_size(SMALL_FONT_SIZE)
                .text_color(theme.muted)
                .child("Changes every paragraph in this style, in all chapters.")
                .into_any_element(),
            self.style.clone().into_any_element(),
        ];
        if self.project.read(cx).can_change_look() {
            let all = button("all-styles", "All styles…", &self.buttons[2], cx)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(StylesWanted::All)))
                .a11y_disabled(false);
            rows.push(div().flex().child(all).into_any_element());
        }
        rows
    }
}

impl Render for TextForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        if self.view.is_some() {
            rows = self.text_rows(cx);
            rows.extend(self.box_rows(cx));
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
