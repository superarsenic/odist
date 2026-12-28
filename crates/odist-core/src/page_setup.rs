use crate::MAX_TEXT_COLUMNS;
use crate::running_text::{PageKind, RunningNames, RunningPart, RunningText, RunningTexts};
use serde_json::{Value, json};
use std::sync::Arc;

const POINTS_PER_MILLIMETRE: f64 = 72.0 / 25.4;
const LARGEST_MARGIN: f64 = 100.0;
const LARGEST_COLUMN_GAP: f64 = 40.0;
const SMALLEST_TEXT_EXTENT: f64 = 30.0;
const LARGEST_FIRST_NUMBER: u32 = 9999;
const LARGEST_ROMAN_NUMERAL: u32 = 3999;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Paper {
    A3,
    #[default]
    A4,
    A5,
    B5,
    Letter,
    Legal,
    Trade,
    Digest,
}

impl Paper {
    pub const ALL: [Self; 8] = [
        Self::A3,
        Self::A4,
        Self::A5,
        Self::B5,
        Self::Letter,
        Self::Legal,
        Self::Trade,
        Self::Digest,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::A3 => "A3",
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::B5 => "B5",
            Self::Letter => "Letter",
            Self::Legal => "Legal",
            Self::Trade => "Trade",
            Self::Digest => "Digest",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|paper| paper.name() == name)
    }

    pub const fn millimetres(self) -> [f64; 2] {
        match self {
            Self::A3 => [297.0, 420.0],
            Self::A4 => [210.0, 297.0],
            Self::A5 => [148.0, 210.0],
            Self::B5 => [176.0, 250.0],
            Self::Letter => [215.9, 279.4],
            Self::Legal => [215.9, 355.6],
            Self::Trade => [152.4, 228.6],
            Self::Digest => [139.7, 215.9],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PageNumberFormat {
    #[default]
    Arabic,
    LowerRoman,
    UpperRoman,
}

impl PageNumberFormat {
    pub const ALL: [Self; 3] = [Self::Arabic, Self::LowerRoman, Self::UpperRoman];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Arabic => "1",
            Self::LowerRoman => "i",
            Self::UpperRoman => "I",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PageNumberPosition {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    #[default]
    BottomCenter,
    BottomRight,
}

impl PageNumberPosition {
    pub const ALL: [Self; 6] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomCenter => "bottom-center",
            Self::BottomRight => "bottom-right",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.name() == name)
    }

    pub const fn is_at_the_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopCenter | Self::TopRight)
    }

    pub const fn is_on_the_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    #[must_use]
    pub const fn mirrored(self) -> Self {
        match self {
            Self::TopLeft => Self::TopRight,
            Self::TopRight => Self::TopLeft,
            Self::BottomLeft => Self::BottomRight,
            Self::BottomRight => Self::BottomLeft,
            Self::TopCenter | Self::BottomCenter => self,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NotePlace {
    #[default]
    EndOfChapter,
    FootOfPage,
}

impl NotePlace {
    pub const ALL: [Self; 2] = [Self::EndOfChapter, Self::FootOfPage];

    pub const fn name(self) -> &'static str {
        match self {
            Self::EndOfChapter => "chapter",
            Self::FootOfPage => "page",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margins {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Margins {
    fn map(self, change: impl Fn(f64) -> f64) -> Self {
        Self {
            top: change(self.top),
            right: change(self.right),
            bottom: change(self.bottom),
            left: change(self.left),
        }
    }

    fn fitted(self, [width, height]: [f64; 2]) -> Self {
        let across = shrinking(self.left + self.right, width);
        let along = shrinking(self.top + self.bottom, height);
        Self {
            top: self.top * along,
            right: self.right * across,
            bottom: self.bottom * along,
            left: self.left * across,
        }
    }
}

fn shrinking(margins: f64, extent: f64) -> f64 {
    let available = extent - SMALLEST_TEXT_EXTENT;
    if margins > available {
        available / margins
    } else {
        1.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageSetup {
    pub pageless: bool,
    pub paper: Paper,
    pub landscape: bool,
    pub margins: Margins,
    pub columns: u8,
    pub column_gap: f64,
    pub page_numbers: bool,
    pub page_number_position: PageNumberPosition,
    pub page_number_format: PageNumberFormat,
    pub first_page_number: u32,
    pub number_first_page: bool,
    pub note_place: NotePlace,
    pub running_texts: RunningTexts,
    pub left_running_texts: RunningTexts,
    pub left_pages_differ: bool,
    pub running_text_on_first_page: bool,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            pageless: false,
            paper: Paper::A4,
            landscape: false,
            margins: Margins {
                top: 25.4,
                right: 25.4,
                bottom: 25.4,
                left: 25.4,
            },
            columns: 1,
            column_gap: 8.0,
            page_numbers: true,
            page_number_position: PageNumberPosition::BottomCenter,
            page_number_format: PageNumberFormat::Arabic,
            first_page_number: 1,
            number_first_page: true,
            note_place: NotePlace::EndOfChapter,
            running_texts: RunningTexts::default(),
            left_running_texts: RunningTexts::default(),
            left_pages_differ: false,
            running_text_on_first_page: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageGeometry {
    pub width: f64,
    pub height: f64,
    pub margins: Margins,
    pub columns: u8,
    pub column_gap: f64,
}

impl PageSetup {
    #[must_use]
    pub fn within_limits(self) -> Self {
        let usual = Self::default();
        let limited = |value: f64, highest: f64, usual: f64| {
            if value.is_finite() {
                value.clamp(0.0, highest)
            } else {
                usual
            }
        };
        Self {
            margins: self
                .margins
                .map(|margin| limited(margin, LARGEST_MARGIN, usual.margins.top)),
            columns: self.columns.clamp(1, MAX_TEXT_COLUMNS),
            column_gap: limited(self.column_gap, LARGEST_COLUMN_GAP, usual.column_gap),
            first_page_number: self.first_page_number.min(LARGEST_FIRST_NUMBER),
            ..self
        }
    }

    pub fn millimetres(&self) -> [f64; 2] {
        let [width, height] = self.paper.millimetres();
        if self.landscape {
            [height, width]
        } else {
            [width, height]
        }
    }

    pub fn in_points(&self) -> PageGeometry {
        let setup = self.clone().within_limits();
        let size = setup.millimetres();
        let margins = setup.margins.fitted(size);
        let [width, height] = size.map(points);
        PageGeometry {
            width,
            height,
            margins: margins.map(points),
            columns: setup.columns,
            column_gap: points(setup.column_gap),
        }
    }

    pub fn page_number(&self, page_index: u32) -> Option<String> {
        let page = PageKind {
            opens_book: page_index == 0,
            ..PageKind::default()
        };
        self.number_place(page)
            .map(|_| self.number_of_page(page_index))
    }

    pub fn is_left_page(&self, page_index: u32) -> bool {
        self.first_page_number
            .saturating_add(page_index)
            .is_multiple_of(2)
    }

    pub fn number_place(&self, page: PageKind) -> Option<PageNumberPosition> {
        if !self.page_numbers || (page.opens_book && !self.number_first_page) {
            return None;
        }
        let is_mirrored = self.left_pages_differ && page.is_left;
        Some(if is_mirrored {
            self.page_number_position.mirrored()
        } else {
            self.page_number_position
        })
    }

    pub fn running_parts(
        &self,
        page: PageKind,
        place: PageNumberPosition,
        names: &RunningNames,
    ) -> Vec<RunningPart> {
        let texts = if self.left_pages_differ && page.is_left {
            &self.left_running_texts
        } else {
            &self.running_texts
        };
        let is_shown = self.running_text_on_first_page || !page.opens_chapter;
        let text = match texts.at(place) {
            _ if !is_shown => None,
            RunningText::Nothing => None,
            RunningText::Project => Some(&names.project),
            RunningText::Chapter => Some(&names.chapter),
            RunningText::Own(text) => Some(text),
        };
        let text = text.filter(|text| !text.trim().is_empty());
        let mut parts = Vec::new();
        parts.extend(text.map(|text| RunningPart::Text(Arc::clone(text))));
        if self.number_place(page) == Some(place) {
            let at = if place.is_on_the_left() {
                0
            } else {
                parts.len()
            };
            parts.insert(at, RunningPart::Number);
        }
        parts
    }

    pub fn number_of_page(&self, page_index: u32) -> String {
        let number = self.first_page_number.saturating_add(page_index);
        match self.page_number_format {
            PageNumberFormat::Arabic => number.to_string(),
            PageNumberFormat::LowerRoman => roman_numeral(number).to_lowercase(),
            PageNumberFormat::UpperRoman => roman_numeral(number),
        }
    }

    pub const fn wide_page_number(&self) -> &'static str {
        match self.page_number_format {
            PageNumberFormat::Arabic => "0000",
            PageNumberFormat::LowerRoman => "lxxxviii",
            PageNumberFormat::UpperRoman => "LXXXVIII",
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "pageless": self.pageless,
            "paper": self.paper.name(),
            "landscape": self.landscape,
            "marginTop": self.margins.top,
            "marginBottom": self.margins.bottom,
            "marginLeft": self.margins.left,
            "marginRight": self.margins.right,
            "columns": self.columns,
            "columnGap": self.column_gap,
            "pageNumbers": self.page_numbers,
            "pageNumberPosition": self.page_number_position.name(),
            "pageNumberFormat": self.page_number_format.name(),
            "firstPageNumber": self.first_page_number,
            "numberFirstPage": self.number_first_page,
            "footnotes": self.note_place.name(),
            "runningTexts": self.running_texts.to_json(),
            "leftRunningTexts": self.left_running_texts.to_json(),
            "leftPagesDiffer": self.left_pages_differ,
            "runningTextOnFirstPage": self.running_text_on_first_page,
        })
    }

    pub fn from_json(value: &Value) -> Self {
        let usual = Self::default();
        let flag = |name: &str, usual| value[name].as_bool().unwrap_or(usual);
        let length = |name: &str, usual| value[name].as_f64().unwrap_or(usual);
        let count = |name: &str, usual: u32| {
            let written = value[name].as_i64();
            written.map_or(usual, |count| {
                u32::try_from(count.clamp(0, u32::MAX.into())).unwrap_or(usual)
            })
        };
        let name = |name: &str| value[name].as_str();
        let columns = count("columns", usual.columns.into());
        Self {
            pageless: flag("pageless", usual.pageless),
            paper: name("paper").and_then(Paper::from_name).unwrap_or_default(),
            landscape: flag("landscape", usual.landscape),
            margins: Margins {
                top: length("marginTop", usual.margins.top),
                right: length("marginRight", usual.margins.right),
                bottom: length("marginBottom", usual.margins.bottom),
                left: length("marginLeft", usual.margins.left),
            },
            columns: u8::try_from(columns).unwrap_or(MAX_TEXT_COLUMNS),
            column_gap: length("columnGap", usual.column_gap),
            page_numbers: flag("pageNumbers", usual.page_numbers),
            page_number_position: name("pageNumberPosition")
                .and_then(PageNumberPosition::from_name)
                .unwrap_or_default(),
            page_number_format: name("pageNumberFormat")
                .and_then(PageNumberFormat::from_name)
                .unwrap_or_default(),
            first_page_number: count("firstPageNumber", usual.first_page_number),
            number_first_page: flag("numberFirstPage", usual.number_first_page),
            note_place: name("footnotes")
                .and_then(NotePlace::from_name)
                .unwrap_or_default(),
            running_texts: RunningTexts::from_json(&value["runningTexts"]),
            left_running_texts: RunningTexts::from_json(&value["leftRunningTexts"]),
            left_pages_differ: flag("leftPagesDiffer", usual.left_pages_differ),
            running_text_on_first_page: flag(
                "runningTextOnFirstPage",
                usual.running_text_on_first_page,
            ),
        }
        .within_limits()
    }
}

fn points(millimetres: f64) -> f64 {
    millimetres * POINTS_PER_MILLIMETRE
}

pub fn roman_numeral(mut number: u32) -> String {
    const NUMERALS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    if number == 0 || number > LARGEST_ROMAN_NUMERAL {
        return number.to_string();
    }
    let mut text = String::new();
    for (value, numeral) in NUMERALS {
        while number >= value {
            text.push_str(numeral);
            number -= value;
        }
    }
    text
}
