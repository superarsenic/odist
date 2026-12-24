use crate::formula::{
    CellNumber, CellReader, DecimalMark, Direction, Formula, FormulaError, FormulaValue, Read,
    is_blank_text, significant,
};
use crate::id_map::IdMap;
use crate::{CellArea, CellPlace, Document, Id, Table, TableCell};
use std::cell::OnceCell;
use std::collections::HashSet;

const MOST_DECIMALS: usize = 10;
const LARGEST_PLAIN_NUMBER: f64 = 1e15;

type Outcome = Result<FormulaValue, FormulaError>;

#[derive(Clone, Copy, Debug)]
struct ReadArea {
    area: CellArea,
    leaves_itself_out: bool,
}

#[derive(Debug)]
struct PlacedFormula {
    cell: TableCell,
    formula: Option<Formula>,
    reads: Vec<ReadArea>,
    is_cyclic: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Cursor {
    read: usize,
    next: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Calculation {
    formulas: Vec<PlacedFormula>,
    indexes: IdMap<usize>,
    order: Vec<usize>,
    component_ends: Vec<usize>,
    tallest: usize,
}

impl Calculation {
    pub(crate) fn of(table: &Table) -> Self {
        let formulas: Vec<PlacedFormula> = table
            .formulas()
            .iter()
            .map(|stored| {
                let formula = Formula::parse(&stored.text);
                let reads = formula.iter().flat_map(Formula::reads);
                let reads = reads.map(|read| area_read(table, &stored.cell, read));
                let reads = reads.filter(|read| table.holds(read.area));
                PlacedFormula {
                    cell: stored.cell,
                    reads: reads.collect(),
                    formula,
                    is_cyclic: false,
                }
            })
            .collect();
        let indexes = formulas.iter().enumerate();
        let mut calculation = Self {
            indexes: indexes
                .map(|(index, formula)| (formula.cell.id, index))
                .collect(),
            order: Vec::with_capacity(formulas.len()),
            component_ends: Vec::new(),
            tallest: formulas
                .iter()
                .map(|formula| formula.cell.row_span)
                .max()
                .unwrap_or_default(),
            formulas,
        };
        for component in Components::of(&calculation, table) {
            let is_cyclic = component.len() > 1 || calculation.reads_itself(table, &component);
            for index in component {
                if let Some(formula) = calculation.formulas.get_mut(index) {
                    formula.is_cyclic = is_cyclic;
                }
                calculation.order.push(index);
            }
            calculation.component_ends.push(calculation.order.len());
        }
        calculation
    }

    fn reads_itself(&self, table: &Table, component: &[usize]) -> bool {
        component.iter().any(|index| {
            let mut cursor = Cursor::default();
            std::iter::from_fn(|| self.next_read(table, *index, &mut cursor))
                .any(|read| read == *index)
        })
    }

    fn next_read(&self, table: &Table, index: usize, cursor: &mut Cursor) -> Option<usize> {
        let reads = &self.formulas.get(index)?.reads;
        while let Some(read) = reads.get(cursor.read) {
            let found = match read.area.corners() {
                (first, last) if first == last => {
                    cursor.read += 1;
                    table
                        .owner(first)
                        .and_then(|cell| self.indexes.get(&cell.id))
                        .copied()
                }
                _ => self.next_in_area(read.area, cursor),
            };
            if found.is_some_and(|found| found != index || !read.leaves_itself_out) {
                return found;
            }
        }
        None
    }

    fn next_in_area(&self, area: CellArea, cursor: &mut Cursor) -> Option<usize> {
        let start = cursor.next.unwrap_or_else(|| {
            let reaches = |formula: &PlacedFormula| formula.cell.place.row + self.tallest;
            self.formulas
                .partition_point(|formula| reaches(formula) <= area.top)
        });
        let candidates = self.formulas.iter().enumerate().skip(start);
        let found = candidates
            .take_while(|(_, formula)| formula.cell.place.row <= area.bottom)
            .find(|(_, formula)| area.touches(&formula.cell))
            .map(|(index, _)| index);
        cursor.next = found.map(|index| index + 1);
        if found.is_none() {
            cursor.read += 1;
        }
        found
    }

    fn stale(&self, table: &Table, changed: &Changed) -> Vec<bool> {
        let Changed::Cells(cells) = changed else {
            return vec![true; self.formulas.len()];
        };
        let cells: Vec<&TableCell> = cells.iter().filter_map(|id| table.cell(*id)).collect();
        let mut stale = vec![false; self.formulas.len()];
        let mut is_any_stale = false;
        let mut start = 0;
        for end in &self.component_ends {
            let component = self.order.get(start..*end).unwrap_or_default();
            start = *end;
            let is_stale = component.iter().any(|index| {
                self.reads_a_changed_cell(*index, &cells)
                    || (is_any_stale && self.reads_a_stale_formula(table, *index, &stale))
            });
            if is_stale {
                is_any_stale = true;
                for index in component {
                    if let Some(stale) = stale.get_mut(*index) {
                        *stale = true;
                    }
                }
            }
        }
        stale
    }

    fn reads_a_changed_cell(&self, index: usize, cells: &[&TableCell]) -> bool {
        self.formulas.get(index).is_some_and(|formula| {
            cells.iter().any(|cell| {
                let mut reads = formula.reads.iter();
                cell.id == formula.cell.id || reads.any(|read| read.area.touches(cell))
            })
        })
    }

    fn reads_a_stale_formula(&self, table: &Table, index: usize, stale: &[bool]) -> bool {
        let mut cursor = Cursor::default();
        std::iter::from_fn(|| self.next_read(table, index, &mut cursor))
            .any(|read| stale.get(read) == Some(&true))
    }

    fn needed_for(&self, table: &Table, stale: &[bool]) -> Vec<bool> {
        let mut needed = stale.to_vec();
        for index in self.order.iter().rev() {
            let is_cyclic = self.formulas.get(*index).is_none_or(|one| one.is_cyclic);
            if is_cyclic || !needed.get(*index).is_some_and(|needed| *needed) {
                continue;
            }
            let mut cursor = Cursor::default();
            while let Some(read) = self.next_read(table, *index, &mut cursor) {
                if let Some(read) = needed.get_mut(read) {
                    *read = true;
                }
            }
        }
        needed
    }
}

fn area_read(table: &Table, cell: &TableCell, read: Read) -> ReadArea {
    let direction = match read {
        Read::Area(area) => {
            return ReadArea {
                area,
                leaves_itself_out: false,
            };
        }
        Read::Toward(direction) => direction,
    };
    let CellPlace { row, column } = cell.place;
    let mut area = CellArea::spanning(cell.place, cell.place);
    match direction {
        Direction::Above => area.top = table.header_row_count().min(row),
        Direction::Below => area.bottom = table.row_count().saturating_sub(1).max(row),
        Direction::Left => area.left = 0,
        Direction::Right => {
            area.left = cell.end_column().saturating_sub(1).max(column);
            area.right = table.column_count().saturating_sub(1).max(area.left);
        }
    }
    ReadArea {
        area,
        leaves_itself_out: true,
    }
}

struct Components<'a> {
    calculation: &'a Calculation,
    table: &'a Table,
    visited: Vec<Option<usize>>,
    lowest: Vec<usize>,
    is_open: Vec<bool>,
    open: Vec<usize>,
    count: usize,
    found: Vec<Vec<usize>>,
}

impl<'a> Components<'a> {
    fn of(calculation: &'a Calculation, table: &'a Table) -> Vec<Vec<usize>> {
        let count = calculation.formulas.len();
        let mut components = Self {
            calculation,
            table,
            visited: vec![None; count],
            lowest: vec![0; count],
            is_open: vec![false; count],
            open: Vec::new(),
            count: 0,
            found: Vec::new(),
        };
        for start in 0..count {
            if components.visited[start].is_none() {
                components.explore(start);
            }
        }
        components.found
    }

    fn enter(&mut self, index: usize) -> (usize, Cursor) {
        self.visited[index] = Some(self.count);
        self.lowest[index] = self.count;
        self.is_open[index] = true;
        self.open.push(index);
        self.count += 1;
        (index, Cursor::default())
    }

    fn explore(&mut self, start: usize) {
        let mut path = vec![self.enter(start)];
        while let Some((index, cursor)) = path.last_mut() {
            let index = *index;
            if let Some(read) = self.calculation.next_read(self.table, index, cursor) {
                match self.visited[read] {
                    None => path.push(self.enter(read)),
                    Some(visited) if self.is_open[read] => {
                        self.lowest[index] = self.lowest[index].min(visited);
                    }
                    Some(_) => {}
                }
                continue;
            }
            path.pop();
            if let Some((reader, _)) = path.last() {
                self.lowest[*reader] = self.lowest[*reader].min(self.lowest[index]);
            }
            if self.visited[index] == Some(self.lowest[index]) {
                self.close(index);
            }
        }
    }

    fn close(&mut self, first: usize) {
        let start = self.open.iter().rposition(|index| *index == first);
        let component = self.open.split_off(start.unwrap_or_default());
        for index in &component {
            self.is_open[*index] = false;
        }
        self.found.push(component);
    }
}

pub(crate) enum Changed<'a> {
    Everything,
    Cells(&'a HashSet<Id>),
}

struct Evaluation<'a> {
    document: &'a Document,
    table: &'a Table,
    calculation: &'a Calculation,
    outcomes: Vec<Option<Outcome>>,
    contents: IdMap<CellContent>,
    mark: OnceCell<DecimalMark>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CellContent {
    Blank,
    Number(CellNumber),
    Words,
}

#[derive(Clone, Copy)]
enum ReadCell {
    Blank,
    Number(f64),
    Words,
}

struct Reader<'a, 'b> {
    evaluation: &'b mut Evaluation<'a>,
    cell: TableCell,
}

impl Evaluation<'_> {
    fn mark(&self) -> DecimalMark {
        *self
            .mark
            .get_or_init(|| self.document.decimal_mark_of_table(self.table))
    }

    fn read(&mut self, cell: Id) -> Result<ReadCell, FormulaError> {
        if let Some(index) = self.calculation.indexes.get(&cell) {
            let outcome = self.outcomes.get(*index).copied().flatten();
            let value = outcome.unwrap_or(Err(FormulaError::Cycle))?;
            return Ok(ReadCell::Number(value.number));
        }
        let document = self.document;
        let content = *self
            .contents
            .entry(cell)
            .or_insert_with(|| document.content_of_cell(cell));
        Ok(match content {
            CellContent::Blank => ReadCell::Blank,
            CellContent::Number(number) => ReadCell::Number(number.value(|| self.mark())),
            CellContent::Words => ReadCell::Words,
        })
    }
}

impl CellReader for Reader<'_, '_> {
    fn number_at(&mut self, place: CellPlace) -> Result<f64, FormulaError> {
        let cell = self.evaluation.table.owner(place);
        let read = self
            .evaluation
            .read(cell.ok_or(FormulaError::Reference)?.id)?;
        match read {
            ReadCell::Number(number) => Ok(number),
            ReadCell::Blank => Ok(0.0),
            ReadCell::Words => Err(FormulaError::Value),
        }
    }

    fn numbers_in(&mut self, read: Read) -> Result<Vec<f64>, FormulaError> {
        let table = self.evaluation.table;
        let read = area_read(table, &self.cell, read);
        if !table.holds(read.area) {
            return Err(FormulaError::Reference);
        }
        let mut numbers = Vec::new();
        for cell in table.cells_in(read.area) {
            if read.leaves_itself_out && cell.id == self.cell.id {
                continue;
            }
            if let ReadCell::Number(number) = self.evaluation.read(cell.id)? {
                numbers.push(number);
            }
        }
        Ok(numbers)
    }
}

impl Document {
    pub(crate) fn text_of_cell(&self, cell: Id) -> String {
        let texts = self.blocks_within(cell).filter_map(|node| node.text());
        let texts: Vec<&str> = texts.map(|text| text.as_str()).collect();
        texts.join(" ")
    }

    pub(crate) fn content_of_cell(&self, cell: Id) -> CellContent {
        let texts = self.blocks_within(cell).filter_map(|node| node.text());
        let mut filled = texts.filter(|text| !is_blank_text(text.as_str()));
        match (filled.next(), filled.next()) {
            (None, _) => CellContent::Blank,
            (Some(only), None) => {
                CellNumber::from_text(only.as_str()).map_or(CellContent::Words, CellContent::Number)
            }
            (Some(_), Some(_)) => CellContent::Words,
        }
    }

    pub(crate) fn decimal_mark_of_cell(&self, cell: Id) -> Option<DecimalMark> {
        if self.node(cell)?.formula().is_some() {
            return None;
        }
        match self.content_of_cell(cell) {
            CellContent::Number(number) => number.mark(),
            CellContent::Blank | CellContent::Words => None,
        }
    }

    pub(crate) fn decimal_mark_of_table(&self, table: &Table) -> DecimalMark {
        let marks = table.cells().iter();
        let mut marks = marks.filter_map(|cell| self.decimal_mark_of_cell(cell.id));
        match marks.next() {
            Some(DecimalMark::Comma) if marks.all(|mark| mark == DecimalMark::Comma) => {
                DecimalMark::Comma
            }
            _ => DecimalMark::Point,
        }
    }

    pub fn formula_results(&self, table: &Table) -> Vec<(Id, String)> {
        self.changed_results(table, &Changed::Everything)
    }

    pub(crate) fn changed_results(&self, table: &Table, changed: &Changed) -> Vec<(Id, String)> {
        let calculation = table.calculation();
        let stale = calculation.stale(table, changed);
        if !stale.contains(&true) {
            return Vec::new();
        }
        let needed = calculation.needed_for(table, &stale);
        let mut evaluation = Evaluation {
            document: self,
            table,
            calculation,
            outcomes: vec![None; calculation.formulas.len()],
            contents: IdMap::default(),
            mark: OnceCell::new(),
        };
        let mut results = Vec::new();
        for index in &calculation.order {
            let (Some(placed), Some(true)) = (calculation.formulas.get(*index), needed.get(*index))
            else {
                continue;
            };
            let outcome = match &placed.formula {
                _ if placed.is_cyclic => Err(FormulaError::Cycle),
                None => Err(FormulaError::Syntax),
                Some(formula) => formula.value(&mut Reader {
                    evaluation: &mut evaluation,
                    cell: placed.cell,
                }),
            };
            if let Some(known) = evaluation.outcomes.get_mut(*index) {
                *known = Some(outcome);
            }
            if stale.get(*index) == Some(&true) {
                let mut text = result_text(outcome);
                let is_fractional = outcome.is_ok() && text.contains('.');
                if is_fractional && evaluation.mark() == DecimalMark::Comma {
                    text = text.replace('.', ",");
                }
                results.push((placed.cell.id, text));
            }
        }
        results
    }
}

fn result_text(outcome: Outcome) -> String {
    let value = match outcome {
        Ok(value) => value,
        Err(error) => return error.text().to_owned(),
    };
    let number = match value.decimals {
        Some(_) => value.number,
        None => significant(value.number),
    };
    if number.abs() >= LARGEST_PLAIN_NUMBER {
        return scientific(number);
    }
    let decimals = value.decimals.unwrap_or(MOST_DECIMALS);
    let mut text = format!("{number:.decimals$}");
    if value.decimals.is_none() {
        text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    match text.strip_prefix('-') {
        Some(positive) if positive.chars().all(|c| matches!(c, '0' | '.')) => positive.to_owned(),
        _ => text,
    }
}

fn scientific(number: f64) -> String {
    let text = format!("{number:.5e}");
    match text.split_once('e') {
        Some((digits, exponent)) => {
            let digits = digits.trim_end_matches('0').trim_end_matches('.');
            format!("{digits}e+{exponent}")
        }
        None => text,
    }
}
