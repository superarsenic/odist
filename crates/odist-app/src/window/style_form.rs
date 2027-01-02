use super::chooser::{Chooser, ChooserEvent, FontOffer, Picked};
use super::fields::{
    Choices, NumberEdited, NumberField, Shown, choice_field, choices, labelled_in, section,
    show_choice,
};
use super::menu_bar::below;
use super::paragraph_fields::{
    LETTERS_OF_STYLES, MIXED_FONTS, Measure, Trait, font_field, in_a_row, letters, switch_button,
};
use super::tab_stops_field::{TabStopsEdited, TabStopsField};
use crate::editor::EditorView;
use crate::files::Project;
use crate::theme::font_size;
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, relative,
};
use gpui_base::A11yDisabledExt;
use gpui_component::select::{SelectEvent, SelectState};
use odist_core::StyleRef;
use odist_core::style::{ParagraphChanges, ParagraphLook};
use std::sync::Arc;

const BELOW_A_FIELD: f32 = 34.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylePlace {
    Panel,
    Dialog,
}

impl StylePlace {
    const fn prefix(self) -> &'static str {
        match self {
            Self::Panel => "style-",
            Self::Dialog => "styles-",
        }
    }
}

struct OpenFonts {
    chooser: Entity<Chooser>,
    _changes: [Subscription; 2],
}

pub struct StyleForm {
    project: Entity<Project>,
    place: StylePlace,
    view: Option<Entity<EditorView>>,
    style: StyleRef,
    look: ParagraphLook,
    own: ParagraphChanges,
    is_enabled: bool,
    numbers: Vec<Entity<NumberField>>,
    traits: Vec<Entity<SelectState<Choices>>>,
    tab_stops: Entity<TabStopsField>,
    font: FocusHandle,
    fonts: Option<OpenFonts>,
    _changes: Vec<Subscription>,
}

impl StyleForm {
    pub fn new(
        project: Entity<Project>,
        place: StylePlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let look = ParagraphLook::default();
        let mut changes = Vec::new();
        let numbers = Measure::OF_STYLES.map(|measure| {
            let kind = measure.kind(look.line_spacing.rule);
            let number = measure.shown(&look);
            let field =
                cx.new(|cx| NumberField::new(kind, number, window, cx).in_place(place.prefix()));
            changes.push(
                cx.subscribe(&field, move |form, _, edited: &NumberEdited, cx| {
                    form.set_number(measure, edited.0, cx);
                }),
            );
            field
        });
        let traits = Trait::ALL.map(|one| {
            let select = choices(one.labels(), one.chosen(&look), window, cx);
            changes.push(cx.subscribe(&select, move |form, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    let look = form.look.clone();
                    form.change(cx, |own| one.set_in_style(*index, &look, own));
                }
            }));
            select
        });
        let tab_stops = cx.new(|cx| TabStopsField::new(place.prefix(), cx));
        changes.push(
            cx.subscribe(&tab_stops, |form, _, edited: &TabStopsEdited, cx| {
                form.change(cx, |own| own.tab_stops = Some(edited.0.clone()));
            }),
        );
        Self {
            project,
            place,
            view: None,
            style: StyleRef::Body,
            look,
            own: ParagraphChanges::default(),
            is_enabled: true,
            numbers: numbers.into(),
            traits: traits.into(),
            tab_stops,
            font: cx.focus_handle().tab_stop(true),
            fonts: None,
            _changes: changes,
        }
    }

    pub const fn style(&self) -> StyleRef {
        self.style
    }

    pub fn shown_look(&self, cx: &App) -> ParagraphLook {
        let mut look = self.look.clone();
        let fonts = self.fonts.as_ref();
        if let Some(family) = fonts.and_then(|fonts| fonts.chooser.read(cx).highlighted_font()) {
            look.font_family = family;
        }
        look
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        style: StyleRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.view = view;
        let project = self.project.read(cx);
        let is_enabled = project.can_change_look();
        let look = project.resolved_styles().paragraph(style);
        let own = project.styles().paragraphs.changes(style);
        let is_same = self.style == style
            && self.is_enabled == is_enabled
            && self.look == *look
            && Some(&self.own) == own;
        if is_same {
            return;
        }
        let (look, own) = (look.clone(), own.cloned().unwrap_or_default());
        self.style = style;
        self.is_enabled = is_enabled;
        self.look = look;
        self.own = own;
        for (measure, field) in Measure::OF_STYLES.into_iter().zip(&self.numbers) {
            let kind = measure.kind(self.look.line_spacing.rule);
            let shown = Shown::number(measure.shown(&self.look));
            field.update(cx, |field, cx| {
                field.show_as(kind, shown, is_enabled, window, cx);
            });
        }
        for (one, select) in Trait::ALL.into_iter().zip(&self.traits) {
            show_choice(select, one.chosen(&self.look), window, cx);
        }
        let stops = self.look.tab_stops.clone();
        let shown = (self.own.tab_stops.is_some(), is_enabled);
        self.tab_stops
            .update(cx, |field, cx| field.show(&stops, shown, window, cx));
        cx.notify();
    }

    pub fn accept_typed(&mut self, cx: &mut Context<Self>) {
        for (measure, field) in Measure::OF_STYLES.into_iter().zip(self.numbers.clone()) {
            let number = field.read(cx).unaccepted(cx);
            if let Some(number) = number {
                self.set_number(measure, number, cx);
            }
        }
        if let Some(stops) = self.tab_stops.read(cx).unaccepted(cx) {
            self.change(cx, |own| own.tab_stops = Some(stops));
        }
    }

    fn set_number(&self, measure: Measure, number: f64, cx: &mut Context<Self>) {
        self.change(cx, |own| measure.set_in_style(number, &self.look, own));
    }

    fn change(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut ParagraphChanges)) {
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

    fn close_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fonts = None;
        window.focus(&self.font, cx);
        cx.notify();
    }

    fn switch_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fonts.is_some() {
            return self.close_fonts(window, cx);
        }
        if !self.is_enabled {
            return;
        }
        let styled = &self.look.font_family;
        let current = (Some(Arc::clone(styled)), Arc::clone(styled));
        let page = self.view.as_ref().map(|view| view.read(cx).page());
        let offer = FontOffer::of(self.project.read(cx), page, current);
        let chooser = cx.new(|cx| Chooser::fonts(offer, window, cx));
        window.focus(&chooser.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&chooser, window, |form, _, event, window, cx| {
            form.close_fonts(window, cx);
            if let ChooserEvent::Picked(Picked::Font(family)) = event {
                form.change(cx, |own| own.font_family = Some(Arc::clone(family)));
            }
        });
        let highlighted = cx.observe(&chooser, |_, _, cx| cx.notify());
        self.fonts = Some(OpenFonts {
            chooser,
            _changes: [answer, highlighted],
        });
        cx.notify();
    }

    fn number(&self, measure: Measure, cx: &App) -> AnyElement {
        let at = Measure::OF_STYLES.iter().position(|one| *one == measure);
        let field = self.numbers[at.unwrap_or(0)].clone();
        let label = field.read(cx).label();
        let is_changed = measure.is_changed(&self.own);
        labelled_in(self.place.prefix(), label, is_changed, field, cx)
    }

    fn list(&self, one: Trait, cx: &App) -> AnyElement {
        let at = Trait::ALL.iter().position(|listed| *listed == one);
        let select = &self.traits[at.unwrap_or(0)];
        let (place, label) = (self.place.prefix(), one.label());
        let field = choice_field(select, place, label, self.is_enabled, cx);
        labelled_in(place, label, one.is_changed(&self.own), field, cx)
    }

    fn font(&self, cx: &mut Context<Self>) -> AnyElement {
        let place = self.place.prefix();
        let popup = self
            .fonts
            .as_ref()
            .map(|fonts| below(BELOW_A_FIELD, fonts.chooser.clone()).into_any_element());
        let family = Some(Arc::clone(&self.look.font_family));
        let field = font_field(
            format!("{place}font"),
            &self.font,
            (family, MIXED_FONTS),
            popup,
            cx,
        )
        .on_click(cx.listener(|form, _, window, cx| form.switch_fonts(window, cx)))
        .a11y_disabled(!self.is_enabled);
        labelled_in(place, "Font", self.own.font_family.is_some(), field, cx)
    }

    fn letters(&self, cx: &mut Context<Self>) -> AnyElement {
        let place = self.place.prefix();
        let mut shown = Vec::new();
        for (name, text, is_on, set) in LETTERS_OF_STYLES {
            let is_on = is_on(&self.look);
            let button = switch_button(format!("{place}{name}"), name.into(), is_on, cx)
                .child(letters(text))
                .on_click(
                    cx.listener(move |form, _, _, cx| form.change(cx, |own| set(own, !is_on))),
                )
                .a11y_disabled(!self.is_enabled);
            shown.push(button.into_any_element());
        }
        let own = &self.own;
        let is_changed = [
            own.bold,
            own.italic,
            own.underline,
            own.all_caps,
            own.small_caps,
        ];
        let is_changed = is_changed.iter().any(Option::is_some);
        labelled_in(place, "Letters", is_changed, in_a_row(shown), cx)
    }
}

impl Focusable for StyleForm {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.font.clone()
    }
}

impl Render for StyleForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_wide = self.place == StylePlace::Dialog;
        let whole = |row: AnyElement| div().w_full().child(row);
        let half = |row: AnyElement| {
            div()
                .map(|cell| {
                    if is_wide {
                        cell.w(relative(0.5)).pr(px(14.0))
                    } else {
                        cell.w_full()
                    }
                })
                .child(row)
        };
        div()
            .flex()
            .flex_wrap()
            .gap_y(space(6.0))
            .text_size(font_size())
            .when(is_wide, |form| form.child(whole(section("FONT", cx))))
            .child(whole(self.font(cx)))
            .child(half(self.number(Measure::Size, cx)))
            .child(half(self.number(Measure::LetterSpacing, cx)))
            .child(whole(self.letters(cx)))
            .when(is_wide, |form| form.child(whole(section("PARAGRAPH", cx))))
            .child(half(self.list(Trait::LineRule, cx)))
            .child(half(self.number(Measure::LineSpacing, cx)))
            .child(half(self.number(Measure::SpaceBefore, cx)))
            .child(half(self.number(Measure::SpaceAfter, cx)))
            .child(half(self.number(Measure::IndentStart, cx)))
            .child(half(self.number(Measure::IndentEnd, cx)))
            .child(half(self.number(Measure::FirstLine, cx)))
            .child(half(self.list(Trait::NextParagraph, cx)))
            .child(half(self.list(Trait::Alignment, cx)))
            .child(half(self.list(Trait::Columns, cx)))
            .child(half(self.list(Trait::StartsOn, cx)))
            .child(half(self.tab_stops.clone().into_any_element()))
    }
}
