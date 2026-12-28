use super::fields::{
    Choices, NumberEdited, NumberField, NumberKind, choice_field, choices, labelled, section,
    show_choice,
};
use crate::files::Project;
use crate::theme::{field_height, font_size, space};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, div,
};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use gpui_component::{Disableable, Sizable};
use odist_core::{
    LONGEST_RUNNING_TEXT, MAX_TEXT_COLUMNS, NotePlace, PageNumberFormat, PageNumberPosition,
    PageSetup, Paper, RunningText, RunningTexts,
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
struct Slot {
    is_on_left_pages: bool,
    place: PageNumberPosition,
}

const RUNNING_TEXTS: [&str; 4] = ["Nothing", "Project title", "Chapter title", "Own text"];
const OWN_TEXT: usize = 3;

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

impl Slot {
    fn all() -> impl Iterator<Item = Self> {
        [false, true].into_iter().flat_map(|is_on_left_pages| {
            PageNumberPosition::ALL.into_iter().map(move |place| Self {
                is_on_left_pages,
                place,
            })
        })
    }

    const fn label(self) -> &'static str {
        match self.place {
            PageNumberPosition::TopLeft | PageNumberPosition::BottomLeft => "Left",
            PageNumberPosition::TopCenter | PageNumberPosition::BottomCenter => "Centre",
            PageNumberPosition::TopRight | PageNumberPosition::BottomRight => "Right",
        }
    }

    const fn area(self) -> &'static str {
        match (self.place.is_at_the_top(), self.is_on_left_pages) {
            (true, false) => "header-",
            (false, false) => "footer-",
            (true, true) => "left-header-",
            (false, true) => "left-footer-",
        }
    }

    const fn texts(self, setup: &PageSetup) -> &RunningTexts {
        if self.is_on_left_pages {
            &setup.left_running_texts
        } else {
            &setup.running_texts
        }
    }

    fn put(self, text: RunningText, setup: &mut PageSetup) {
        let texts = if self.is_on_left_pages {
            &mut setup.left_running_texts
        } else {
            &mut setup.running_texts
        };
        texts.put(self.place, text);
    }

    fn chosen(self, setup: &PageSetup) -> usize {
        match self.texts(setup).at(self.place) {
            RunningText::Nothing => 0,
            RunningText::Project => 1,
            RunningText::Chapter => 2,
            RunningText::Own(_) => OWN_TEXT,
        }
    }

    fn choose(self, index: usize, own: &str, setup: &mut PageSetup) {
        let text = match index {
            1 => RunningText::Project,
            2 => RunningText::Chapter,
            OWN_TEXT => RunningText::own(own),
            _ => RunningText::Nothing,
        };
        self.put(text, setup);
    }

    fn own_text(self, setup: &PageSetup) -> Option<&str> {
        match self.texts(setup).at(self.place) {
            RunningText::Own(text) => Some(text),
            _ => None,
        }
    }
}

struct SlotField {
    slot: Slot,
    choices: Entity<SelectState<Choices>>,
    typed: Entity<InputState>,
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

fn set_left_pages_differ(setup: &mut PageSetup, is_on: bool) {
    setup.left_pages_differ = is_on;
    if is_on && setup.left_running_texts == RunningTexts::default() {
        setup.left_running_texts = setup.running_texts.mirrored();
    }
}

pub struct PageForm {
    project: Entity<Project>,
    choices: Vec<Entity<SelectState<Choices>>>,
    numbers: Vec<Entity<NumberField>>,
    slots: Vec<SlotField>,
    _changes: Vec<Subscription>,
}

impl PageForm {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let setup = project.read(cx).page_setup().clone();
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
        let mut slots = Vec::new();
        for slot in Slot::all() {
            let select = choices(&RUNNING_TEXTS, slot.chosen(&setup), window, cx);
            changes.push(cx.subscribe(&select, move |form, _, event, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    form.choose_running_text(slot, *index, cx);
                }
            }));
            let text = slot.own_text(&setup).unwrap_or_default().to_owned();
            let typed = cx.new(|cx| {
                InputState::new(window, cx)
                    .validate(|text, _| text.chars().count() <= LONGEST_RUNNING_TEXT)
                    .default_value(text)
            });
            changes.push(
                cx.subscribe(&typed, move |form, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        let mut setup = form.project.read(cx).page_setup().clone();
                        form.take_typed_text(slot, &mut setup, cx);
                        form.change(|shown| *shown = setup, cx);
                    }
                }),
            );
            slots.push(SlotField {
                slot,
                choices: select,
                typed,
            });
        }
        let form = Self {
            slots,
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
        let mut setup = self.project.read(cx).page_setup().clone();
        for field in &self.slots {
            self.take_typed_text(field.slot, &mut setup, cx);
        }
        for (number, field) in NUMBERS.iter().zip(&self.numbers) {
            if number.is_possible(&setup) {
                number.set(field.read(cx).typed_number(cx), &mut setup);
            }
        }
        if self.can_change(cx) && &setup != self.project.read(cx).page_setup() {
            self.change(|shown| *shown = setup, cx);
        }
    }

    fn choose_running_text(&self, slot: Slot, index: usize, cx: &mut Context<Self>) {
        let typed = self.typed_text(slot, cx);
        self.change(|setup| slot.choose(index, &typed, setup), cx);
    }

    fn typed_text(&self, slot: Slot, cx: &App) -> String {
        let field = self.slots.iter().find(|field| field.slot == slot);
        field.map_or_else(String::new, |field| {
            field.typed.read(cx).value().to_string()
        })
    }

    fn take_typed_text(&self, slot: Slot, setup: &mut PageSetup, cx: &App) {
        if slot.own_text(setup).is_some() {
            slot.choose(OWN_TEXT, &self.typed_text(slot, cx), setup);
        }
    }

    fn change(&self, change: impl FnOnce(&mut PageSetup), cx: &mut Context<Self>) {
        self.project
            .update(cx, |project, cx| project.change_page_setup(change, cx));
    }

    fn can_change(&self, cx: &App) -> bool {
        self.project.read(cx).can_change_look()
    }

    fn show(&self, window: &mut Window, cx: &mut Context<Self>) {
        let setup = self.project.read(cx).page_setup().clone();
        let can_change = self.can_change(cx);
        for field in &self.slots {
            show_choice(&field.choices, field.slot.chosen(&setup), window, cx);
            let Some(text) = field.slot.own_text(&setup) else {
                continue;
            };
            field.typed.update(cx, |typed, cx| {
                if typed.value().as_ref() != text {
                    typed.set_value(text.to_owned(), window, cx);
                }
            });
        }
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
        let content = choice_field(select, "", choice.label(), is_enabled, cx);
        labelled(choice.label(), content, cx)
    }

    fn number(&self, number: Number, cx: &App) -> AnyElement {
        let field = self.numbers[place(&NUMBERS, number)].clone();
        labelled(number.kind().label, field, cx)
    }

    fn running_texts(
        &self,
        title: &'static str,
        (is_on_left_pages, is_at_the_top): (bool, bool),
        setup: &PageSetup,
        cx: &App,
    ) -> Vec<AnyElement> {
        let is_enabled = self.can_change(cx);
        let mut rows = vec![section(title, cx)];
        let fields = self.slots.iter().filter(|field| {
            field.slot.is_on_left_pages == is_on_left_pages
                && field.slot.place.is_at_the_top() == is_at_the_top
        });
        for field in fields {
            let slot = field.slot;
            let content = choice_field(&field.choices, slot.area(), slot.label(), is_enabled, cx);
            rows.push(labelled(slot.label(), content, cx));
            if slot.own_text(setup).is_some() {
                let typed = Input::new(&field.typed)
                    .small()
                    .h(field_height())
                    .text_size(font_size())
                    .disabled(!is_enabled);
                let typed = div()
                    .debug_selector(move || format!("{}text-{}", slot.area(), slot.label()))
                    .w_full()
                    .child(typed);
                rows.push(labelled("Text", typed, cx));
            }
        }
        rows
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

impl Render for PageForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let setup = self.project.read(cx).page_setup().clone();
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
            let titles = if setup.left_pages_differ {
                ["HEADER OF RIGHT PAGES", "FOOTER OF RIGHT PAGES"]
            } else {
                ["HEADER", "FOOTER"]
            };
            rows.extend(self.running_texts(titles[0], (false, true), &setup, cx));
            rows.extend(self.running_texts(titles[1], (false, false), &setup, cx));
            if setup.left_pages_differ {
                rows.extend(self.running_texts("HEADER OF LEFT PAGES", (true, true), &setup, cx));
                rows.extend(self.running_texts("FOOTER OF LEFT PAGES", (true, false), &setup, cx));
            }
            rows.push(section("HEADER AND FOOTER", cx));
            rows.push(self.switch(
                "Different left pages",
                setup.left_pages_differ,
                true,
                set_left_pages_differ,
                cx,
            ));
            rows.push(self.switch(
                "On the first page of a chapter",
                setup.running_text_on_first_page,
                true,
                |setup, is_on| setup.running_text_on_first_page = is_on,
                cx,
            ));
        }
        div().flex().flex_col().gap(space(6.0)).children(rows)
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
        for slot in Slot::all() {
            for index in 0..RUNNING_TEXTS.len() {
                let mut setup = PageSetup::default();
                slot.choose(index, "Ann", &mut setup);
                assert_eq!(slot.chosen(&setup), index, "{slot:?}");
                let is_own = slot.own_text(&setup) == Some("Ann");
                assert_eq!(is_own, index == OWN_TEXT);
            }
        }
        for number in NUMBERS {
            let mut setup = PageSetup::default();
            number.set(number.kind().most, &mut setup);
            assert_eq!(setup, setup.clone().within_limits(), "{number:?}");
            assert_eq!(number.shown(&setup), number.kind().most);
        }
    }
}
