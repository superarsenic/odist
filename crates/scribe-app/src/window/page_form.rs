use super::fields::{
    Choices, NumberEdited, NumberField, NumberKind, choice_field, choices, labelled, show_choice,
};
use crate::files::Project;
use crate::theme::{SMALL_FONT_SIZE, Theme};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div, px,
};
use gpui_component::Disableable;
use gpui_component::checkbox::Checkbox;
use gpui_component::select::{SelectEvent, SelectState};
use scribe_core::{
    MAX_TEXT_COLUMNS, NotePlace, PageNumberFormat, PageNumberPosition, PageSetup, Paper,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Layout,
    Paper,
    Orientation,
    Footnotes,
    Position,
    Format,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Number {
    Top,
    Bottom,
    Left,
    Right,
    Columns,
    Gap,
    First,
}

const CHOICES: [Choice; 6] = [
    Choice::Layout,
    Choice::Paper,
    Choice::Orientation,
    Choice::Footnotes,
    Choice::Position,
    Choice::Format,
];

const NUMBERS: [Number; 7] = [
    Number::Top,
    Number::Bottom,
    Number::Left,
    Number::Right,
    Number::Columns,
    Number::Gap,
    Number::First,
];

impl Choice {
    const fn label(self) -> &'static str {
        match self {
            Self::Layout => "Layout",
            Self::Paper => "Paper",
            Self::Orientation => "Orientation",
            Self::Footnotes => "Footnotes",
            Self::Position => "Position",
            Self::Format => "Format",
        }
    }

    const fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Layout => &["Pages", "Pageless"],
            Self::Paper => &[
                "A3 (297 × 420 mm)",
                "A4 (210 × 297 mm)",
                "A5 (148 × 210 mm)",
                "B5 (176 × 250 mm)",
                "Letter (8.5 × 11 in)",
                "Legal (8.5 × 14 in)",
                "US Trade (6 × 9 in)",
                "Digest (5.5 × 8.5 in)",
            ],
            Self::Orientation => &["Portrait", "Landscape"],
            Self::Footnotes => &["End of the chapter", "Bottom of the page"],
            Self::Position => &[
                "Top left",
                "Top centre",
                "Top right",
                "Bottom left",
                "Bottom centre",
                "Bottom right",
            ],
            Self::Format => &["1, 2, 3", "i, ii, iii", "I, II, III"],
        }
    }

    fn chosen(self, setup: &PageSetup) -> usize {
        match self {
            Self::Layout => setup.pageless.into(),
            Self::Paper => place(&Paper::ALL, setup.paper),
            Self::Orientation => setup.landscape.into(),
            Self::Footnotes => place(&NotePlace::ALL, setup.note_place),
            Self::Position => place(&PageNumberPosition::ALL, setup.page_number_position),
            Self::Format => place(&PageNumberFormat::ALL, setup.page_number_format),
        }
    }

    fn choose(self, index: usize, setup: &mut PageSetup) {
        match self {
            Self::Layout => setup.pageless = index == 1,
            Self::Paper => setup.paper = at(&Paper::ALL, index),
            Self::Orientation => setup.landscape = index == 1,
            Self::Footnotes => setup.note_place = at(&NotePlace::ALL, index),
            Self::Position => {
                setup.page_number_position = at(&PageNumberPosition::ALL, index);
            }
            Self::Format => setup.page_number_format = at(&PageNumberFormat::ALL, index),
        }
    }

    fn is_possible(self, setup: &PageSetup) -> bool {
        setup.page_numbers || !matches!(self, Self::Position | Self::Format)
    }
}

impl Number {
    fn kind(self) -> NumberKind {
        let margin = |label| NumberKind {
            label,
            least: 0.0,
            most: 100.0,
            step: 1.0,
            decimals: 1,
            unit: "mm",
        };
        let count = |label, least, most| NumberKind {
            label,
            least,
            most,
            step: 1.0,
            decimals: 0,
            unit: "",
        };
        match self {
            Self::Top => margin("Top margin"),
            Self::Bottom => margin("Bottom margin"),
            Self::Left => margin("Left margin"),
            Self::Right => margin("Right margin"),
            Self::Columns => count("Columns", 1.0, MAX_TEXT_COLUMNS.into()),
            Self::Gap => NumberKind {
                most: 40.0,
                ..margin("Gap")
            },
            Self::First => count("Start at", 0.0, 9999.0),
        }
    }

    fn shown(self, setup: &PageSetup) -> f64 {
        match self {
            Self::Top => setup.margins.top,
            Self::Bottom => setup.margins.bottom,
            Self::Left => setup.margins.left,
            Self::Right => setup.margins.right,
            Self::Columns => setup.columns.into(),
            Self::Gap => setup.column_gap,
            Self::First => setup.first_page_number.into(),
        }
    }

    fn set(self, number: f64, setup: &mut PageSetup) {
        match self {
            Self::Top => setup.margins.top = number,
            Self::Bottom => setup.margins.bottom = number,
            Self::Left => setup.margins.left = number,
            Self::Right => setup.margins.right = number,
            Self::Columns => setup.columns = number as u8,
            Self::Gap => setup.column_gap = number,
            Self::First => setup.first_page_number = number as u32,
        }
    }

    fn is_possible(self, setup: &PageSetup) -> bool {
        match self {
            Self::Gap => setup.columns > 1,
            Self::First => setup.page_numbers,
            _ => true,
        }
    }
}

fn place<T: PartialEq>(all: &[T], wanted: T) -> usize {
    all.iter().position(|one| *one == wanted).unwrap_or(0)
}

fn at<T: Copy + Default>(all: &[T], index: usize) -> T {
    all.get(index).copied().unwrap_or_default()
}

pub struct PageForm {
    project: Entity<Project>,
    choices: Vec<Entity<SelectState<Choices>>>,
    numbers: Vec<Entity<NumberField>>,
    _changes: Vec<Subscription>,
}

impl PageForm {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let setup = *project.read(cx).page_setup();
        let mut changes = vec![cx.observe_in(&project, window, |form, _, window, cx| {
            form.show(window, cx);
        })];
        let mut selects = Vec::new();
        for choice in CHOICES {
            let select = choices(choice.labels(), choice.chosen(&setup), window, cx);
            changes.push(cx.subscribe(&select, move |form, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    let index = *index;
                    form.change(|setup| choice.choose(index, setup), cx);
                }
            }));
            selects.push(select);
        }
        let mut numbers = Vec::new();
        for number in NUMBERS {
            let field =
                cx.new(|cx| NumberField::new(number.kind(), number.shown(&setup), window, cx));
            changes.push(
                cx.subscribe(&field, move |form, _, edited: &NumberEdited, cx| {
                    form.change(|setup| number.set(edited.0, setup), cx);
                }),
            );
            numbers.push(field);
        }
        let form = Self {
            project,
            choices: selects,
            numbers,
            _changes: changes,
        };
        form.show(window, cx);
        form
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.choices[0].update(cx, |choices, cx| choices.focus(window, cx));
    }

    pub fn accept_typed(&self, cx: &mut Context<Self>) {
        let mut setup = *self.project.read(cx).page_setup();
        for (number, field) in NUMBERS.iter().zip(&self.numbers) {
            if number.is_possible(&setup) {
                number.set(field.read(cx).typed_number(cx), &mut setup);
            }
        }
        if self.can_change(cx) && setup != *self.project.read(cx).page_setup() {
            self.change(|shown| *shown = setup, cx);
        }
    }

    fn change(&self, change: impl FnOnce(&mut PageSetup), cx: &mut Context<Self>) {
        self.project
            .update(cx, |project, cx| project.change_page_setup(change, cx));
    }

    fn can_change(&self, cx: &App) -> bool {
        self.project.read(cx).can_change_page_setup()
    }

    fn show(&self, window: &mut Window, cx: &mut Context<Self>) {
        let setup = *self.project.read(cx).page_setup();
        let can_change = self.can_change(cx);
        for (choice, select) in CHOICES.iter().zip(&self.choices) {
            show_choice(select, choice.chosen(&setup), window, cx);
        }
        for (number, field) in NUMBERS.iter().zip(&self.numbers) {
            let is_enabled = can_change && number.is_possible(&setup);
            field.update(cx, |field, cx| {
                field.show(number.shown(&setup), is_enabled, window, cx);
            });
        }
        cx.notify();
    }

    fn choice(&self, choice: Choice, setup: &PageSetup, cx: &App) -> AnyElement {
        let select = &self.choices[place(&CHOICES, choice)];
        let is_enabled = self.can_change(cx) && choice.is_possible(setup);
        let content = choice_field(select, choice.label(), is_enabled, cx);
        labelled(choice.label(), content, cx)
    }

    fn number(&self, number: Number, cx: &App) -> AnyElement {
        let field = self.numbers[place(&NUMBERS, number)].clone();
        labelled(number.kind().label, field, cx)
    }

    fn switch(
        &self,
        label: &'static str,
        is_on: bool,
        is_enabled: bool,
        change: fn(&mut PageSetup, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let switch = Checkbox::new(label)
            .label(label)
            .checked(is_on)
            .disabled(!is_enabled || !self.can_change(cx))
            .on_click(cx.listener(move |form, is_on: &bool, _, cx| {
                form.change(|setup| change(setup, *is_on), cx);
            }));
        div()
            .debug_selector(move || format!("switch-{label}"))
            .child(switch)
            .into_any_element()
    }
}

fn section(title: &'static str, cx: &App) -> AnyElement {
    div()
        .pt(px(10.0))
        .text_size(SMALL_FONT_SIZE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(Theme::of(cx).muted)
        .child(title)
        .into_any_element()
}

impl Render for PageForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let setup = *self.project.read(cx).page_setup();
        let mut rows = vec![self.choice(Choice::Layout, &setup, cx)];
        if !setup.pageless {
            rows.extend([
                self.choice(Choice::Paper, &setup, cx),
                self.choice(Choice::Orientation, &setup, cx),
                self.number(Number::Top, cx),
                self.number(Number::Bottom, cx),
                self.number(Number::Left, cx),
                self.number(Number::Right, cx),
                self.choice(Choice::Footnotes, &setup, cx),
                section("COLUMNS", cx),
                self.number(Number::Columns, cx),
                self.number(Number::Gap, cx),
                section("PAGE NUMBERS", cx),
                self.switch(
                    "Show page numbers",
                    setup.page_numbers,
                    true,
                    |setup, is_on| setup.page_numbers = is_on,
                    cx,
                ),
                self.choice(Choice::Position, &setup, cx),
                self.choice(Choice::Format, &setup, cx),
                self.number(Number::First, cx),
                self.switch(
                    "Number the first page",
                    setup.number_first_page,
                    setup.page_numbers,
                    |setup, is_on| setup.number_first_page = is_on,
                    cx,
                ),
            ]);
        }
        div().flex().flex_col().gap(px(6.0)).children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_and_number_of_the_form_reaches_the_page_setup() {
        for choice in CHOICES {
            for index in 0..choice.labels().len() {
                let mut setup = PageSetup::default();
                choice.choose(index, &mut setup);
                assert_eq!(choice.chosen(&setup), index, "{choice:?}");
            }
        }
        for number in NUMBERS {
            let mut setup = PageSetup::default();
            number.set(number.kind().most, &mut setup);
            assert_eq!(setup, setup.within_limits(), "{number:?}");
            assert_eq!(number.shown(&setup), number.kind().most);
        }
    }
}
