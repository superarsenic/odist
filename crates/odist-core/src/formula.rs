use crate::{CellArea, CellPlace, Table};

const DEEPEST_NESTING: usize = 60;
const LONGEST_COLUMN_NAME: usize = 3;
const LONGEST_ROW_NUMBER: usize = 5;
const MOST_DECIMALS: f64 = 10.0;
const SIGNIFICANT_DIGITS: usize = 15;
const THOUSANDS_DIGITS: usize = 3;
const LAKH_DIGITS: usize = 2;
const BROKEN_REFERENCE: &str = "#REF!";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormulaError {
    Syntax,
    Reference,
    Value,
    DivisionByZero,
    Cycle,
}

impl FormulaError {
    pub const fn text(self) -> &'static str {
        match self {
            Self::Syntax => "#ERROR!",
            Self::Reference => BROKEN_REFERENCE,
            Self::Value => "#VALUE!",
            Self::DivisionByZero => "#DIV/0!",
            Self::Cycle => "#CYCLE!",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecimalMark {
    Point,
    Comma,
}

impl DecimalMark {
    const fn letter(self) -> char {
        match self {
            Self::Point => '.',
            Self::Comma => ',',
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Point => Self::Comma,
            Self::Comma => Self::Point,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellNumber {
    value: f64,
    value_with_comma: Option<f64>,
    mark: Option<DecimalMark>,
}

impl CellNumber {
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let is_around = |letter| is_blank(letter) || is_unit(letter);
        let is_minus = |letter| matches!(letter, '-' | '\u{2212}');
        let trimmed = text.trim_matches(is_around);
        let bracketed = trimmed
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'));
        let signed = bracketed.or_else(|| trimmed.strip_prefix(is_minus));
        let digits = signed.unwrap_or(trimmed).trim_matches(is_around);
        let number = Self::from_digits(digits)?;
        Some(if signed.is_some() {
            Self {
                value: -number.value,
                value_with_comma: number.value_with_comma.map(|value| -value),
                ..number
            }
        } else {
            number
        })
    }

    fn from_digits(text: &str) -> Option<Self> {
        let with_point = value_read_with(text, DecimalMark::Point);
        let with_comma = value_read_with(text, DecimalMark::Comma);
        let is_marked = text.trim_end_matches(['.', ',']).contains(['.', ',']);
        let clearly = |mark: DecimalMark| is_marked.then_some(mark);
        let (value, value_with_comma, mark) = match (with_point, with_comma) {
            (Some(value), Some(other)) => (value, is_marked.then_some(other), None),
            (Some(value), None) => (value, None, clearly(DecimalMark::Point)),
            (None, Some(value)) => (value, None, clearly(DecimalMark::Comma)),
            (None, None) => return None,
        };
        Some(Self {
            value,
            value_with_comma,
            mark,
        })
    }

    pub(crate) fn mark(self) -> Option<DecimalMark> {
        self.mark
    }

    pub(crate) fn value(self, mark_of_table: impl FnOnce() -> DecimalMark) -> f64 {
        self.value_with_comma
            .filter(|_| mark_of_table() == DecimalMark::Comma)
            .unwrap_or(self.value)
    }
}

const fn is_blank(letter: char) -> bool {
    matches!(letter, '\t') || is_blank_between_groups(letter)
}

const fn is_blank_between_groups(letter: char) -> bool {
    matches!(letter, ' ' | '\u{a0}' | '\u{202f}')
}

const fn is_unit(letter: char) -> bool {
    matches!(letter, '$' | '€' | '£' | '¥' | '%')
}

pub(crate) fn is_blank_text(text: &str) -> bool {
    text.chars().all(is_blank)
}

fn value_read_with(text: &str, mark: DecimalMark) -> Option<f64> {
    let (whole, fraction) = text.split_once(mark.letter()).unwrap_or((text, ""));
    if !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let whole = if whole.is_empty() && !fraction.is_empty() {
        String::from("0")
    } else if whole.contains(mark.other().letter()) {
        let groups: Vec<&str> = whole.split(mark.other().letter()).collect();
        let may_be_indian = mark == DecimalMark::Point;
        let is_grouped = are_thousands(&groups) || (may_be_indian && are_lakhs(&groups));
        joined_digits(&groups).filter(|_| is_grouped)?
    } else {
        let groups: Vec<&str> = whole.split(is_blank_between_groups).collect();
        joined_digits(&groups).filter(|_| groups.len() == 1 || are_thousands(&groups))?
    };
    format!("{whole}.{fraction}").parse().ok()
}

fn joined_digits(groups: &[&str]) -> Option<String> {
    let are_digits =
        |group: &&str| !group.is_empty() && group.bytes().all(|byte| byte.is_ascii_digit());
    groups.iter().all(are_digits).then(|| groups.concat())
}

fn starts_groups(first: &str, most_digits: usize) -> bool {
    first.len() <= most_digits && !first.starts_with('0')
}

fn are_thousands(groups: &[&str]) -> bool {
    groups.split_first().is_some_and(|(first, later)| {
        let mut later = later.iter();
        starts_groups(first, THOUSANDS_DIGITS) && later.all(|group| group.len() == THOUSANDS_DIGITS)
    })
}

fn are_lakhs(groups: &[&str]) -> bool {
    let [first, between @ .., last] = groups else {
        return false;
    };
    let mut between = between.iter();
    starts_groups(first, LAKH_DIGITS)
        && between.all(|group| group.len() == LAKH_DIGITS)
        && last.len() == THOUSANDS_DIGITS
}

impl CellPlace {
    pub fn name(self) -> String {
        let mut letters = Vec::new();
        let mut rest = self.column + 1;
        while rest > 0 {
            let letter = u8::try_from((rest - 1) % 26).unwrap_or_default();
            letters.push(char::from(b'A' + letter));
            rest = (rest - 1) / 26;
        }
        let column: String = letters.into_iter().rev().collect();
        format!("{column}{}", self.row + 1)
    }
}

struct Reference {
    first: CellPlace,
    last: Option<CellPlace>,
    length: usize,
}

impl Reference {
    fn at_start(text: &str) -> Option<Self> {
        let (first, length) = place_at_start(text)?;
        let last = text
            .get(length..)
            .and_then(|rest| rest.strip_prefix(':'))
            .and_then(place_at_start);
        Some(Self {
            first,
            last: last.map(|(place, _)| place),
            length: length + last.map_or(0, |(_, length)| length + 1),
        })
    }

    fn area(&self) -> CellArea {
        CellArea::spanning(self.first, self.last.unwrap_or(self.first))
    }
}

fn place_at_start(text: &str) -> Option<(CellPlace, usize)> {
    let bytes = text.as_bytes();
    let count = |bytes: &[u8], is_counted: fn(&u8) -> bool| {
        bytes.iter().take_while(|byte| is_counted(byte)).count()
    };
    let letters = count(bytes, u8::is_ascii_alphabetic);
    let (name, rest) = bytes.split_at_checked(letters)?;
    let digits = count(rest, u8::is_ascii_digit);
    let (number, rest) = rest.split_at_checked(digits)?;
    let runs_on = rest
        .first()
        .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'(');
    let is_readable = (1..=LONGEST_COLUMN_NAME).contains(&letters)
        && (1..=LONGEST_ROW_NUMBER).contains(&digits)
        && !runs_on;
    if !is_readable {
        return None;
    }
    let column = name.iter().fold(0, |column, letter| {
        column * 26 + usize::from(letter.to_ascii_uppercase() - b'A') + 1
    });
    let row = number
        .iter()
        .fold(0, |row, digit| row * 10 + usize::from(digit - b'0'));
    let place = CellPlace {
        row: row.checked_sub(1)?,
        column: column - 1,
    };
    Some((place, letters + digits))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Above,
    Below,
    Left,
    Right,
}

impl Direction {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "ABOVE" => Self::Above,
            "BELOW" => Self::Below,
            "LEFT" => Self::Left,
            "RIGHT" => Self::Right,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Function {
    Sum,
    Count,
    Product,
    Min,
    Max,
    Average,
    Round,
    Abs,
}

impl Function {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "SUM" => Self::Sum,
            "COUNT" => Self::Count,
            "PRODUCT" => Self::Product,
            "MIN" => Self::Min,
            "MAX" => Self::Max,
            "AVERAGE" => Self::Average,
            "ROUND" => Self::Round,
            "ABS" => Self::Abs,
            _ => return None,
        })
    }

    fn accepts(self, arguments: usize) -> bool {
        match self {
            Self::Round => arguments <= 2,
            Self::Abs => arguments == 1,
            _ => true,
        }
    }

    fn applied(self, arguments: &[Vec<f64>]) -> Result<FormulaValue, FormulaError> {
        let numbers = || arguments.iter().flatten().copied();
        let count = arguments.iter().map(Vec::len).sum::<usize>() as f64;
        let or_zero = |number: Option<f64>| number.unwrap_or_default();
        match self {
            Self::Sum => checked(numbers().sum()),
            Self::Count => checked(count),
            Self::Product => checked(or_zero(numbers().reduce(|one, other| one * other))),
            Self::Min => checked(or_zero(numbers().reduce(f64::min))),
            Self::Max => checked(or_zero(numbers().reduce(f64::max))),
            Self::Average if count == 0.0 => Err(FormulaError::DivisionByZero),
            Self::Average => checked(numbers().sum::<f64>() / count),
            Self::Abs => checked(single(arguments, 0)?.abs()),
            Self::Round => rounded(single(arguments, 0)?, single(arguments, 1)?),
        }
    }
}

pub(crate) fn significant(number: f64) -> f64 {
    let digits = format!("{number:.precision$e}", precision = SIGNIFICANT_DIGITS - 1);
    digits.parse().unwrap_or(number)
}

fn single(arguments: &[Vec<f64>], index: usize) -> Result<f64, FormulaError> {
    match arguments.get(index).map(Vec::as_slice) {
        None | Some([]) => Ok(0.0),
        Some([only]) => Ok(*only),
        Some(_) => Err(FormulaError::Value),
    }
}

fn rounded(number: f64, decimals: f64) -> Result<FormulaValue, FormulaError> {
    let decimals = decimals.clamp(-MOST_DECIMALS, MOST_DECIMALS).trunc();
    let factor = 10_f64.powf(decimals);
    let rounded = checked(significant(number * factor).round() / factor)?;
    Ok(FormulaValue {
        decimals: Some(decimals.max(0.0) as usize),
        ..rounded
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FormulaValue {
    pub(crate) number: f64,
    pub(crate) decimals: Option<usize>,
}

fn checked(number: f64) -> Result<FormulaValue, FormulaError> {
    let value = FormulaValue {
        number,
        decimals: None,
    };
    number
        .is_finite()
        .then_some(value)
        .ok_or(FormulaError::Value)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Number(f64),
    Cell(CellPlace),
    BrokenReference,
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Percent,
    Negate,
    Open,
    Area(CellArea),
    Toward(Direction),
    Argument,
    Call(Function),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Read {
    Area(CellArea),
    Toward(Direction),
}

pub(crate) trait CellReader {
    fn number_at(&mut self, place: CellPlace) -> Result<f64, FormulaError>;
    fn numbers_in(&mut self, read: Read) -> Result<Vec<f64>, FormulaError>;
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Formula(Vec<Step>);

impl Formula {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut parser = Parser {
            text,
            steps: Vec::new(),
            nesting: 0,
        };
        parser.take('=');
        parser.sum()?;
        parser.skip_blanks();
        parser.text.is_empty().then_some(Self(parser.steps))
    }

    pub(crate) fn reads(&self) -> impl Iterator<Item = Read> {
        self.0.iter().filter_map(|step| match step {
            Step::Cell(place) => Some(Read::Area(CellArea::spanning(*place, *place))),
            Step::Area(area) => Some(Read::Area(*area)),
            Step::Toward(direction) => Some(Read::Toward(*direction)),
            _ => None,
        })
    }

    pub(crate) fn value(&self, cells: &mut impl CellReader) -> Result<FormulaValue, FormulaError> {
        let mut values: Vec<FormulaValue> = Vec::new();
        let mut calls: Vec<Vec<Vec<f64>>> = Vec::new();
        for step in &self.0 {
            let value = match step {
                Step::Number(number) => checked(*number)?,
                Step::Cell(place) => checked(cells.number_at(*place)?)?,
                Step::BrokenReference => return Err(FormulaError::Reference),
                Step::Add => combined(&mut values, |left, right| Ok(left + right))?,
                Step::Subtract => combined(&mut values, |left, right| Ok(left - right))?,
                Step::Multiply => combined(&mut values, |left, right| Ok(left * right))?,
                Step::Divide => combined(&mut values, |left, right| {
                    if right == 0.0 {
                        Err(FormulaError::DivisionByZero)
                    } else {
                        Ok(left / right)
                    }
                })?,
                Step::Power => combined(&mut values, |left, right| Ok(left.powf(right)))?,
                Step::Percent => checked(taken(&mut values)?.number / 100.0)?,
                Step::Negate => {
                    let value = taken(&mut values)?;
                    FormulaValue {
                        number: -value.number,
                        ..value
                    }
                }
                Step::Open => {
                    calls.push(Vec::new());
                    continue;
                }
                Step::Area(area) => {
                    add_argument(&mut calls, cells.numbers_in(Read::Area(*area))?);
                    continue;
                }
                Step::Toward(direction) => {
                    add_argument(&mut calls, cells.numbers_in(Read::Toward(*direction))?);
                    continue;
                }
                Step::Argument => {
                    let value = taken(&mut values)?;
                    add_argument(&mut calls, vec![value.number]);
                    continue;
                }
                Step::Call(function) => function.applied(&calls.pop().unwrap_or_default())?,
            };
            values.push(value);
        }
        taken(&mut values)
    }
}

fn add_argument(calls: &mut [Vec<Vec<f64>>], numbers: Vec<f64>) {
    if let Some(arguments) = calls.last_mut() {
        arguments.push(numbers);
    }
}

fn taken(values: &mut Vec<FormulaValue>) -> Result<FormulaValue, FormulaError> {
    values.pop().ok_or(FormulaError::Syntax)
}

fn combined(
    values: &mut Vec<FormulaValue>,
    combine: impl FnOnce(f64, f64) -> Result<f64, FormulaError>,
) -> Result<FormulaValue, FormulaError> {
    let right = taken(values)?;
    let left = taken(values)?;
    checked(combine(left.number, right.number)?)
}

struct Parser<'a> {
    text: &'a str,
    steps: Vec<Step>,
    nesting: usize,
}

impl Parser<'_> {
    fn skip_blanks(&mut self) {
        self.text = self.text.trim_start_matches([' ', '\t']);
    }

    fn skip(&mut self, length: usize) {
        self.text = self.text.get(length..).unwrap_or_default();
    }

    fn take(&mut self, letter: char) -> bool {
        self.skip_blanks();
        let rest = self.text.strip_prefix(letter);
        self.text = rest.unwrap_or(self.text);
        rest.is_some()
    }

    fn sum(&mut self) -> Option<()> {
        self.nesting += 1;
        if self.nesting > DEEPEST_NESTING {
            return None;
        }
        self.product()?;
        loop {
            let step = if self.take('+') {
                Step::Add
            } else if self.take('-') {
                Step::Subtract
            } else {
                break;
            };
            self.product()?;
            self.steps.push(step);
        }
        self.nesting -= 1;
        Some(())
    }

    fn product(&mut self) -> Option<()> {
        self.signed()?;
        loop {
            let step = if self.take('*') {
                Step::Multiply
            } else if self.take('/') {
                Step::Divide
            } else {
                return Some(());
            };
            self.signed()?;
            self.steps.push(step);
        }
    }

    fn signed(&mut self) -> Option<()> {
        let mut is_negative = false;
        loop {
            if self.take('-') {
                is_negative = !is_negative;
            } else if !self.take('+') {
                break;
            }
        }
        self.power()?;
        self.negate_if(is_negative);
        Some(())
    }

    fn negate_if(&mut self, is_negative: bool) {
        if is_negative {
            self.steps.push(Step::Negate);
        }
    }

    fn power(&mut self) -> Option<()> {
        self.percentage()?;
        if self.take('^') {
            let is_negative = self.take('-');
            self.percentage()?;
            self.negate_if(is_negative);
            self.steps.push(Step::Power);
        }
        Some(())
    }

    fn percentage(&mut self) -> Option<()> {
        self.operand()?;
        while self.take('%') {
            self.steps.push(Step::Percent);
        }
        Some(())
    }

    fn operand(&mut self) -> Option<()> {
        if self.take('(') {
            self.sum()?;
            return self.take(')').then_some(());
        }
        if let Some(rest) = self.text.strip_prefix(BROKEN_REFERENCE) {
            self.text = rest;
            self.steps.push(Step::BrokenReference);
            return Some(());
        }
        if self
            .text
            .starts_with(|c: char| c.is_ascii_digit() || c == '.')
        {
            return self.number();
        }
        if let Some(reference) = Reference::at_start(self.text) {
            self.skip(reference.length);
            self.steps.push(Step::Cell(reference.first));
            return reference.last.is_none().then_some(());
        }
        self.function()
    }

    fn number(&mut self) -> Option<()> {
        let mut has_point = false;
        let end = self.text.find(|letter: char| {
            let is_first_point = letter == '.' && !std::mem::replace(&mut has_point, true);
            !letter.is_ascii_digit() && !is_first_point
        });
        let length = end.unwrap_or(self.text.len());
        let number = self.text.get(..length)?.parse::<f64>().ok()?;
        self.skip(length);
        self.steps.push(Step::Number(number));
        number.is_finite().then_some(())
    }

    fn word(&mut self) -> String {
        let is_letter = |letter: char| letter.is_ascii_alphabetic();
        let end = self.text.find(|letter| !is_letter(letter));
        let length = end.unwrap_or(self.text.len());
        let word = self.text.get(..length).unwrap_or_default();
        let word = word.to_ascii_uppercase();
        self.skip(length);
        word
    }

    fn function(&mut self) -> Option<()> {
        let function = Function::from_name(&self.word())?;
        if !self.take('(') {
            return None;
        }
        self.steps.push(Step::Open);
        let mut arguments = 0;
        loop {
            self.argument()?;
            arguments += 1;
            if !self.take(',') && !self.take(';') {
                break;
            }
        }
        self.steps.push(Step::Call(function));
        (self.take(')') && function.accepts(arguments)).then_some(())
    }

    fn argument(&mut self) -> Option<()> {
        self.skip_blanks();
        let start = self.text;
        if let Some(reference) = Reference::at_start(self.text) {
            self.skip(reference.length);
            self.skip_blanks();
            let stands_alone = self.text.is_empty() || self.text.starts_with([',', ';', ')']);
            if reference.last.is_some() || stands_alone {
                self.steps.push(Step::Area(reference.area()));
                return Some(());
            }
            self.text = start;
        }
        if let Some(direction) = Direction::from_name(&self.word()) {
            self.steps.push(Step::Toward(direction));
            return Some(());
        }
        self.text = start;
        self.sum()?;
        self.steps.push(Step::Argument);
        Some(())
    }
}

pub fn is_formula(text: &str) -> bool {
    Formula::parse(text).is_some()
}

pub fn stored_formula(typed: &str) -> String {
    let spaces = [' ', '\t', '\r', '\n'];
    let formula = typed.trim_start_matches([' ', '\t', '\r', '\n', '=']);
    formula.trim_end_matches(spaces).to_ascii_uppercase()
}

pub(crate) fn moved_with_cells(formula: &str, before: &Table, after: &Table) -> String {
    let mut moved = String::new();
    let mut rest = formula;
    let mut starts_a_word = true;
    while let Some(letter) = rest.chars().next() {
        let reference = starts_a_word.then(|| Reference::at_start(rest)).flatten();
        let length = reference
            .as_ref()
            .map_or(letter.len_utf8(), |reference| reference.length);
        let (part, following) = rest.split_at(length);
        let part_after = reference.as_ref().and_then(|reference| {
            let last = reference.last.unwrap_or(reference.first);
            before.owner(reference.first)?;
            before.owner(last)?;
            Some(moved_reference(reference, before, after))
        });
        moved.push_str(part_after.as_deref().unwrap_or(part));
        starts_a_word = reference.is_none() && !letter.is_ascii_alphanumeric();
        rest = following;
    }
    moved
}

fn moved_reference(reference: &Reference, before: &Table, after: &Table) -> String {
    let cells = before.cells_in(reference.area());
    let mut kept = cells.iter().filter_map(|cell| after.cell(cell.id));
    let Some(first) = kept.next() else {
        return BROKEN_REFERENCE.to_owned();
    };
    if reference.last.is_none() {
        return first.place.name();
    }
    let whole = CellArea::spanning(first.place, first.place).around(first);
    let area = kept.fold(whole, CellArea::around);
    let (first, last) = area.corners();
    format!("{}:{}", first.name(), last.name())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Option<(f64, Option<DecimalMark>)> {
        let number = CellNumber::from_text(text)?;
        assert_eq!(number.value_with_comma, None, "{text}");
        Some((number.value, number.mark))
    }

    #[test]
    fn numbers_are_read_with_units_groups_and_both_decimal_marks() {
        let plain = |value| Some((value, None));
        let point = |value| Some((value, Some(DecimalMark::Point)));
        let comma = |value| Some((value, Some(DecimalMark::Comma)));
        let expected = [
            ("42", plain(42.0)),
            ("007", plain(7.0)),
            (" 1\u{a0}200\u{202f}000 € ", plain(1_200_000.0)),
            ("1 234 567", plain(1_234_567.0)),
            ("$1,200.50", point(1200.5)),
            ("1.200,50", comma(1200.5)),
            ("1,5", comma(1.5)),
            ("0,125", comma(0.125)),
            ("1234,567", comma(1234.567)),
            ("1 234,567", comma(1234.567)),
            ("1234.567", point(1234.567)),
            ("0.125", point(0.125)),
            (".125", point(0.125)),
            ("1,200,000", point(1_200_000.0)),
            ("1.234.567", comma(1_234_567.0)),
            ("1,23,456", point(123_456.0)),
            ("12,34,567", point(1_234_567.0)),
            ("1,23,45,678.50", point(12_345_678.5)),
            ("15%", plain(15.0)),
            ("5.", plain(5.0)),
        ];
        for (text, read) in expected {
            assert_eq!(number(text), read, "{text}");
        }
    }

    #[test]
    fn a_single_group_of_three_digits_can_be_read_in_two_ways() {
        for (text, value, value_with_comma) in
            [("1,234", 1234.0, 1.234), ("-12.500", -12.5, -12500.0)]
        {
            let expected = CellNumber {
                value,
                value_with_comma: Some(value_with_comma),
                mark: None,
            };
            assert_eq!(CellNumber::from_text(text), Some(expected));
        }
    }

    #[test]
    fn a_number_is_negative_with_a_sign_before_it_or_in_brackets() {
        let negative = [
            "-3",
            "\u{2212}3",
            "- 3",
            "$-3",
            "-$3",
            "€ -3",
            "(3)",
            "($3)",
            "$(3)",
            "(3) €",
        ];
        for text in negative {
            assert_eq!(number(text), Some((-3.0, None)), "{text}");
        }
        for text in ["3-", "--3", "-(3)", "(-3)", "(3", "3)", "()", "1-2", "-$-3"] {
            assert_eq!(number(text), None, "{text}");
        }
    }

    #[test]
    fn dates_loose_digits_and_words_are_no_numbers() {
        let texts = [
            "",
            " ",
            "Price",
            "-",
            ".",
            ",",
            "$",
            "1e5",
            "7 days",
            "24.12.2026",
            "12 24",
            "1 2",
            "1234 567",
            "0 123",
            "1 234.567,8",
            "1,23,45",
            "1,2,345",
            "123,45,678",
            "0,12,345",
            "1.23.456",
            "1 23 456",
            "1.5.2",
            "1,,234",
            "1  234",
            "1\t234",
            "3 $ 4",
            "inf",
            "nan",
        ];
        for text in texts {
            assert_eq!(number(text), None, "{text}");
        }
    }

    #[test]
    fn only_complete_formulas_are_accepted() {
        let complete = [
            "SUM(ABOVE)",
            "A1",
            "ROUND(A1:B2, 2)",
            "2^-1",
            "1/0",
            "AVERAGE(B1)",
            "=1 + 2",
            "5.",
            "#REF!+1",
            "SUM(A1; 2)",
            "1%%",
        ];
        for formula in complete {
            assert!(is_formula(formula), "{formula}");
        }
        let incomplete = [
            "",
            "1+",
            "SUM(",
            "SUM",
            "NOPE(1)",
            "A1:B2",
            "1 2",
            "ROUND()",
            "2..3",
            "A0",
            ".",
            "ABS(1, 2)",
            "ROUND(1, 2, 3)",
            "2^3^2",
            "A1é",
            "ABCD1",
            "A123456",
            "SUM2(1)",
            "1E5",
        ];
        for formula in incomplete {
            assert!(!is_formula(formula), "{formula}");
        }
        let long = |letter: &str| letter.repeat(100_000);
        assert!(!is_formula(&long("(")));
        assert!(!is_formula(&long("-")));
        assert!(!is_formula(&long("9")));
        assert!(is_formula(&format!("1{}", long("%"))));
        assert!(is_formula(&format!("1{}", long("+1"))));
    }

    #[test]
    fn cells_are_named_by_letters_and_numbers() {
        let name = |row, column| CellPlace { row, column }.name();
        assert_eq!(name(0, 0), "A1");
        assert_eq!(name(9, 25), "Z10");
        assert_eq!(name(0, 26), "AA1");
        assert_eq!(name(0, 701), "ZZ1");
        assert_eq!(name(0, 702), "AAA1");
        let place = place_at_start("aaa1").unwrap().0;
        assert_eq!(place.column, 702);
    }

    #[test]
    fn a_typed_formula_is_stored_in_capitals_without_its_sign() {
        assert_eq!(stored_formula(" = sum(above)\n"), "SUM(ABOVE)");
        assert_eq!(stored_formula(" == "), "");
    }
}
