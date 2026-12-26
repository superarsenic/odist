use super::color_chooser::{ColorChooser, ColorEvent};
use super::commands::TablePlace;
use super::fields::{
    Choices, DISABLED_OPACITY, NumberEdited, NumberField, Shown, choice_field, choices, labelled,
    show_choice,
};
use super::menu_bar::below;
use super::paragraph_fields::{BELOW_A_FIELD, color_field};
use super::table_fields::{ACTIONS, Action, Number, PARTS, PLACES, Section, TURNS, chosen_in};
use super::table_gallery::TableGallery;
use super::toolbar::{described, icon, shading_on_page, shading_swatches, title_of};
use crate::borders::{BorderEdit, BorderPicker, BorderTarget, Edges, SharedLook};
use crate::editor::{
    EditorCommand, EditorView, FormattingPlace, Page, Refusal, TableCommand, TableValue,
    TableValues, can_be_formula,
};
use crate::files::Project;
use crate::theme::{FIELD_HEIGHT, FONT_SIZE, RADIUS, SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, point,
    prelude::FluentBuilder, px,
};
use gpui_base::A11yDisabledExt;
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use gpui_component::tooltip::Tooltip;
use scribe_commands::Command;
use scribe_workspace::Switch;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

const INSERT: Action = Action {
    command: "editor.table.insertSized",
    label: "Insert table…",
};
const SUM: Action = Action {
    command: "editor.table.sum",
    label: "Sum",
};
const FITTING: [Action; 2] = [
    Action {
        command: "editor.table.fitContent",
        label: "Fit to content",
    },
    Action {
        command: "editor.table.fitPage",
        label: "Fit to page width",
    },
];
const ROW_BREAKS: &str = "editor.table.rowBreaks";
const OPENS_IN_TABLES: &str = "view.tableSettings.automatic";
const USUAL_FORMULA: &str = "=SUM(ABOVE)";
const REFUSED_FORMULA: &str =
    "This formula is not complete. Try =SUM(ABOVE), =B2*C2 or =ROUND(AVERAGE(A1:A5); 2).";
const CHEVRON: f32 = 12.0;

pub struct TableCommandAsked(pub &'static Command);

#[derive(Default)]
struct BordersOfView(RefCell<Option<Entity<EditorView>>>);

impl BorderTarget for BordersOfView {
    fn look(&self, edges: Edges, cx: &App) -> Option<SharedLook> {
        let view = self.0.borrow().clone()?;
        view.read(cx).page().shared_borders(edges)
    }

    fn change(&self, edit: BorderEdit, window: &mut Window, cx: &mut App) {
        let view = self.0.borrow().clone();
        if let Some(view) = view {
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| page.draw_borders(edit));
            });
        }
    }
}

struct OpenColors {
    colors: Entity<ColorChooser>,
    _answer: Subscription,
}

pub struct TableForm {
    project: Entity<Project>,
    view: Option<Entity<EditorView>>,
    values: Option<TableValues>,
    seen: Option<(FormattingPlace, Option<f64>)>,
    folded: HashSet<Section>,
    wanted_at_top: Option<Section>,
    scroll: ScrollHandle,
    numbers: Vec<Entity<NumberField>>,
    place: Entity<SelectState<Choices>>,
    turn: Entity<SelectState<Choices>>,
    formula: Entity<InputState>,
    refused_formula: Option<String>,
    borders: Entity<BorderPicker>,
    bordered: Rc<BordersOfView>,
    gallery: Entity<TableGallery>,
    insert: FocusHandle,
    colors: Option<OpenColors>,
    _changes: Vec<Subscription>,
}

impl EventEmitter<TableCommandAsked> for TableForm {}

impl TableForm {
    pub fn new(
        project: Entity<Project>,
        scroll: ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut changes = Vec::new();
        let numbers = Number::ALL.map(|number| {
            let field = cx.new(|cx| {
                NumberField::new(number.kind(None), 0.0, window, cx).in_place(Number::PLACE)
            });
            changes.push(cx.subscribe_in(
                &field,
                window,
                move |form, _, edited: &NumberEdited, window, cx| {
                    form.set(number.value(edited.0), window, cx);
                },
            ));
            field
        });
        let place = choices(&PLACES.map(|(label, _)| label), 0, window, cx);
        let turn = choices(&TURNS.map(|(label, _)| label), 0, window, cx);
        changes.push(
            cx.subscribe_in(&place, window, |form, _, event, window, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    form.run(TableCommand::Place(PLACES[*index].1), window, cx);
                }
            }),
        );
        changes.push(
            cx.subscribe_in(&turn, window, |form, _, event, window, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    form.run(TableCommand::TurnText(TURNS[*index].1), window, cx);
                }
            }),
        );
        let formula = cx.new(|cx| InputState::new(window, cx).placeholder(USUAL_FORMULA));
        changes.push(cx.subscribe_in(&formula, window, Self::formula_edited));
        let bordered = Rc::<BordersOfView>::default();
        let target = Rc::clone(&bordered);
        let gallery = cx.new(|cx| TableGallery::new(project.clone(), window, cx));
        Self {
            project,
            view: None,
            values: None,
            seen: None,
            folded: HashSet::new(),
            wanted_at_top: None,
            scroll,
            numbers: numbers.into(),
            place,
            turn,
            formula,
            refused_formula: None,
            borders: cx.new(|cx| BorderPicker::new(target, window, cx)),
            bordered,
            gallery,
            insert: cx.focus_handle(),
            colors: None,
            _changes: changes,
        }
    }

    pub fn focus(&mut self, place: TablePlace, window: &mut Window, cx: &mut Context<Self>) {
        if self.values.is_none() {
            window.focus(&self.insert, cx);
            return;
        }
        let section = match place {
            TablePlace::Size => Section::Size,
            TablePlace::Style => Section::Style,
            TablePlace::Borders => Section::Borders,
            TablePlace::Formula => Section::Contents,
        };
        self.folded.remove(&section);
        self.wanted_at_top = Some(section);
        match place {
            TablePlace::Size => window.focus(&self.numbers[0].focus_handle(cx), cx),
            TablePlace::Style => self
                .gallery
                .update(cx, |gallery, cx| gallery.focus(window, cx)),
            TablePlace::Borders => self.borders.update(cx, |borders, cx| {
                borders.focus(window, cx);
            }),
            TablePlace::Formula => self.formula.update(cx, |formula, cx| {
                formula.focus(window, cx);
                formula.select_all(window, cx);
            }),
        }
        cx.notify();
    }

    pub fn follow(
        &mut self,
        view: Option<Entity<EditorView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = view.as_ref().map(|view| view.read(cx).page());
        let values = page.and_then(Page::table_values);
        let place = page.map(|page| {
            let available = values.as_ref().map(|values| values.available);
            (page.formatting_place(), available)
        });
        if self.view == view && self.seen == place {
            return;
        }
        self.view.clone_from(&view);
        self.bordered.0.replace(view.clone());
        self.gallery
            .update(cx, |gallery, cx| gallery.follow(view, cx));
        self.seen = place;
        self.values = values;
        self.show_values(window, cx);
        self.borders
            .update(cx, |borders, cx| borders.refresh(window, cx));
        cx.notify();
    }

    fn show_values(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_formula(window, cx);
        let Some(values) = &self.values else {
            return;
        };
        for (number, field) in Number::ALL.into_iter().zip(&self.numbers) {
            let kind = number.kind(Some(values));
            let shown = Shown::number(number.shown(values));
            field.update(cx, |field, cx| {
                field.show_as(kind, shown, number.is_enabled(values), window, cx);
            });
        }
        let place = chosen_in(&PLACES, values.alignment);
        let turn = chosen_in(&TURNS, values.direction);
        show_choice(&self.place, place, window, cx);
        show_choice(&self.turn, turn, window, cx);
    }

    fn show_formula(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused_formula = None;
        let stored = self.values.as_ref().map(|values| values.formula.clone());
        let stored = stored.unwrap_or_default();
        self.formula.update(cx, |formula, cx| {
            if formula.value() != stored {
                formula.set_value(stored, window, cx);
            }
        });
        cx.notify();
    }

    pub fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.values.is_none() {
            return;
        }
        for (number, field) in Number::ALL.into_iter().zip(self.numbers.clone()) {
            let typed = field.read(cx).unaccepted(cx);
            if let Some(typed) = typed {
                self.set(number.value(typed), window, cx);
            }
        }
        self.borders
            .update(cx, |borders, cx| borders.accept_typed(window, cx));
        self.gallery
            .update(cx, |gallery, cx| gallery.accept_typed(window, cx));
    }

    fn change(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Page) -> Result<(), Refusal>,
    ) {
        if let Some(view) = &self.view {
            view.update(cx, |view, cx| view.format(window, cx, change));
        }
    }

    fn set(&self, value: TableValue, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |page| page.set_in_table(value));
    }

    fn run(&self, command: TableCommand, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |page| page.run(EditorCommand::Table(command)));
    }

    fn formula_edited(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => self.accept_formula(window, cx),
            InputEvent::Blur => self.show_formula(window, cx),
            InputEvent::Change => cx.notify(),
            InputEvent::Focus => {}
        }
    }

    fn accept_formula(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.formula.read(cx).value().to_string();
        if can_be_formula(&typed) {
            self.set(TableValue::Formula(typed), window, cx);
            if let Some(view) = &self.view {
                window.focus(&view.focus_handle(cx), cx);
            }
        } else {
            self.refused_formula = Some(typed);
        }
        cx.notify();
    }

    fn fold(&mut self, section: Section, cx: &mut Context<Self>) {
        if !self.folded.remove(&section) {
            self.folded.insert(section);
        }
        cx.notify();
    }

    fn switch_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.colors.take().is_some() {
            return cx.notify();
        }
        let before = window.focused(cx);
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let current = self.values.as_ref().and_then(|values| values.shading);
        let swatches = shading_swatches(has_pages, cx);
        let colors = cx.new(|cx| ColorChooser::new("Shading", swatches, current, window, cx));
        window.focus(&colors.focus_handle(cx), cx);
        let answer = cx.subscribe_in(&colors, window, move |form, _, event, window, cx| {
            form.colors = None;
            if let Some(before) = &before {
                window.focus(before, cx);
            }
            if let ColorEvent::Picked(color) = event {
                form.set(TableValue::Shading(*color), window, cx);
            }
            cx.notify();
        });
        self.colors = Some(OpenColors {
            colors,
            _answer: answer,
        });
        cx.notify();
    }

    fn scrolling_to(&self, section: Section, cx: &Context<Self>) -> Option<AnyElement> {
        if self.wanted_at_top != Some(section) {
            return None;
        }
        let form = cx.weak_entity();
        let scroll = self.scroll.clone();
        let place = canvas(
            move |bounds, window, cx| {
                let below_top = bounds.top() - scroll.bounds().top();
                window.defer(cx, move |_, cx| {
                    let offset = scroll.offset();
                    let most = scroll.max_offset().y;
                    let y = (offset.y - below_top).max(-most).min(px(0.0));
                    scroll.set_offset(point(offset.x, y));
                    let _ = form.update(cx, |form, cx| {
                        form.wanted_at_top = None;
                        cx.notify();
                    });
                });
            },
            |_, (), _, _| {},
        );
        Some(place.absolute().size_full().into_any_element())
    }

    fn heading(&self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let is_open = !self.folded.contains(&section);
        let title = section.title();
        let chevron = if is_open {
            "chevronDown"
        } else {
            "chevronRight"
        };
        div()
            .id(title)
            .debug_selector(move || format!("section-{title}"))
            .role(Role::Button)
            .aria_label(title)
            .aria_expanded(is_open)
            .tab_index(0)
            .relative()
            .mt(px(8.0))
            .h(px(22.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .hover(|style| style.bg(theme.hover))
            .text_size(SMALL_FONT_SIZE)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted)
            .children(self.scrolling_to(section, cx))
            .child(icon(chevron, CHEVRON, theme.muted))
            .child(title)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |form, _, _, cx| form.fold(section, cx)))
            .into_any_element()
    }

    fn action(&self, action: Action, cx: &mut Context<Self>) -> Option<AnyElement> {
        let command = Command::find(action.command)?;
        let page = self.view.as_ref()?.read(cx).page();
        let is_enabled = page.meets(command.needs);
        let theme = Theme::of(cx);
        let hint = described(title_of(action.command), action.command, cx);
        let button = div()
            .id(action.command)
            .debug_selector(move || format!("action-{}", action.command))
            .role(Role::Button)
            .aria_label(action.label)
            .h(FIELD_HEIGHT)
            .px(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.control)
            .child(action.label)
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .map(|button| {
                if is_enabled {
                    button
                        .tab_index(0)
                        .hover(|style| style.bg(theme.hover))
                        .focus(|style| style.border_color(theme.accent))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(TableCommandAsked(command));
                        }))
                } else {
                    button.opacity(DISABLED_OPACITY)
                }
            })
            .when(action == INSERT, |button| {
                button.track_focus(&self.insert.clone().tab_stop(true))
            })
            .a11y_disabled(!is_enabled);
        Some(button.into_any_element())
    }

    fn actions(&self, actions: &[Action], cx: &mut Context<Self>) -> AnyElement {
        let mut shown = Vec::new();
        for action in actions {
            shown.extend(self.action(*action, cx));
        }
        div()
            .grid()
            .grid_cols(2)
            .gap(px(6.0))
            .children(shown)
            .into_any_element()
    }

    fn number(&self, number: Number, cx: &App) -> AnyElement {
        let at = Number::ALL.iter().position(|one| *one == number);
        let field = self.numbers[at.unwrap_or(0)].clone();
        labelled(field.read(cx).label(), field, cx)
    }

    fn choice(choices: &Entity<SelectState<Choices>>, label: &'static str, cx: &App) -> AnyElement {
        labelled(
            label,
            choice_field(choices, Number::PLACE, label, true, cx),
            cx,
        )
    }

    fn formula_rows(&self, can_hold: bool, cx: &App) -> Vec<AnyElement> {
        let input = Input::new(&self.formula)
            .aria_label("Formula")
            .disabled(!can_hold)
            .h(FIELD_HEIGHT)
            .text_size(FONT_SIZE);
        let field = div()
            .debug_selector(|| "table-field-Formula".into())
            .when(!can_hold, |field| field.opacity(DISABLED_OPACITY))
            .child(input);
        let mut rows = vec![labelled("Formula", field, cx)];
        let typed = self.formula.read(cx).value();
        if self.refused_formula.as_deref() == Some(typed.as_ref()) {
            rows.push(
                div()
                    .id("formula-refused")
                    .debug_selector(|| "formula-refused".into())
                    .role(Role::Alert)
                    .aria_label(REFUSED_FORMULA)
                    .child(REFUSED_FORMULA)
                    .into_any_element(),
            );
        }
        rows
    }

    fn switch(
        &self,
        label: &'static str,
        is_on: bool,
        command: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let switch = Checkbox::new(label)
            .label(label)
            .checked(is_on)
            .on_click(cx.listener(move |_, _: &bool, _, cx| {
                if let Some(command) = Command::find(command) {
                    cx.emit(TableCommandAsked(command));
                }
            }));
        div()
            .debug_selector(move || format!("switch-{label}"))
            .child(switch)
            .into_any_element()
    }

    fn parts(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut switches = Vec::new();
        for (label, command) in PARTS {
            let page = self.view.as_ref().map(|view| view.read(cx).page());
            let is_on = TableCommand::called(command)
                .zip(page)
                .is_some_and(|(part, page)| page.is_on_in_table(part));
            switches.push(self.switch(label, is_on, command, cx));
        }
        div()
            .grid()
            .grid_cols(2)
            .gap(px(6.0))
            .children(switches)
            .into_any_element()
    }

    fn shading(&self, values: &TableValues, cx: &mut Context<Self>) -> AnyElement {
        let has_pages = !self.project.read(cx).page_setup().pageless;
        let shown = values
            .shading
            .map(|color| shading_on_page(color, has_pages, cx));
        let text = values
            .shading
            .map_or_else(|| "No shading".into(), |color| color.text().into_owned());
        let popup = self.colors.as_ref();
        let popup = popup.map(|open| below(BELOW_A_FIELD, open.colors.clone()));
        let field = color_field("Shading", shown, text, popup, cx)
            .on_click(cx.listener(|form, _, window, cx| form.switch_colors(window, cx)))
            .a11y_disabled(false);
        labelled("Colour", field, cx)
    }

    fn rows_of(
        &self,
        section: Section,
        values: &TableValues,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        match section {
            Section::Rows => vec![self.actions(&ACTIONS, cx)],
            Section::Contents => {
                let mut rows = self.formula_rows(values.can_hold_formula, cx);
                rows.push(self.actions(&[SUM], cx));
                rows.push(Self::choice(&self.turn, "Text direction", cx));
                rows
            }
            Section::Style => vec![self.gallery.clone().into_any_element(), self.parts(cx)],
            Section::Size => vec![
                self.number(Number::Width, cx),
                Self::choice(&self.place, "Position", cx),
                self.number(Number::Indent, cx),
                self.number(Number::ColumnWidth, cx),
                self.number(Number::RowHeight, cx),
                self.switch(
                    "Rows may break across pages",
                    values.breaks_across_pages,
                    ROW_BREAKS,
                    cx,
                ),
                self.actions(&FITTING, cx),
            ],
            Section::Borders => vec![self.borders.clone().into_any_element()],
            Section::Shading => vec![self.shading(values, cx)],
            Section::Padding => Number::PADDING
                .into_iter()
                .map(|side| self.number(side, cx))
                .collect(),
        }
    }
}

impl Render for TableForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        if let Some(values) = self.values.clone() {
            for section in Section::ALL {
                rows.push(self.heading(section, cx));
                if !self.folded.contains(&section) {
                    rows.extend(self.rows_of(section, &values, cx));
                }
            }
        } else {
            rows.push(self.actions(&[INSERT], cx));
        }
        let settings = self.project.read(cx).settings();
        let opens = settings.is_some_and(|settings| settings.is_on(Switch::TableSettingsInTables));
        rows.push(self.switch(
            "Show these settings inside tables",
            opens,
            OPENS_IN_TABLES,
            cx,
        ));
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .text_size(FONT_SIZE)
            .children(rows)
    }
}
