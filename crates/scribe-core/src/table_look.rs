use crate::style::{
    BorderLine, PartLines, Shading, TablePart, TableStyle, TableStyles, number_up_to,
};
use crate::{CellPlace, ColorChoice, Document, Id, Look, Node, Table, TableCell, attribute};
use serde_json::Value;
use std::cmp::Ordering;
use std::sync::Arc;

pub const MAX_CELL_PADDING: f64 = 200.0;
pub const MAX_ROW_HEIGHT: f64 = 5_000.0;
pub const NARROWEST_SHARE: f64 = 0.01;

const INDENT_UNITS: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellSide {
    Top,
    Right,
    Bottom,
    Left,
}

impl CellSide {
    pub const ALL: [Self; 4] = [Self::Top, Self::Right, Self::Bottom, Self::Left];

    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Right => Self::Left,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
        }
    }

    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    pub const fn border_attribute(self) -> &'static str {
        match self {
            Self::Top => "border-top",
            Self::Right => "border-right",
            Self::Bottom => "border-bottom",
            Self::Left => "border-left",
        }
    }

    pub(crate) fn beyond(self, place: CellPlace) -> Option<CellPlace> {
        let CellPlace { row, column } = place;
        let (row, column) = match self {
            Self::Top => (row.checked_sub(1)?, column),
            Self::Right => (row, column + 1),
            Self::Bottom => (row + 1, column),
            Self::Left => (row, column.checked_sub(1)?),
        };
        Some(CellPlace { row, column })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellPadding {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Default for CellPadding {
    fn default() -> Self {
        Self {
            top: 3.75,
            right: 6.0,
            bottom: 3.75,
            left: 6.0,
        }
    }
}

impl CellPadding {
    pub fn from_text(text: &str) -> Option<Self> {
        let sides: Vec<f64> = text
            .split(' ')
            .map(|word| number_up_to(word, MAX_CELL_PADDING))
            .collect::<Option<_>>()?;
        let [top, right, bottom, left] = sides.try_into().ok()?;
        Some(Self {
            top,
            right,
            bottom,
            left,
        })
    }

    pub fn text(self) -> String {
        let [top, right, bottom, left] = [self.top, self.right, self.bottom, self.left]
            .map(|side| side.clamp(0.0, MAX_CELL_PADDING));
        format!("{top:.2} {right:.2} {bottom:.2} {left:.2}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VerticalAlignment {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDirection {
    #[default]
    Across,
    Upwards,
    Downwards,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TableAlignment {
    #[default]
    Start,
    Center,
    End,
}

impl VerticalAlignment {
    pub const fn name(self) -> Option<&'static str> {
        match self {
            Self::Top => None,
            Self::Middle => Some("middle"),
            Self::Bottom => Some("bottom"),
        }
    }
}

impl TextDirection {
    pub const fn name(self) -> Option<&'static str> {
        match self {
            Self::Across => None,
            Self::Upwards => Some("up"),
            Self::Downwards => Some("down"),
        }
    }
}

impl TableAlignment {
    pub(crate) const fn name(self) -> Option<&'static str> {
        match self {
            Self::Start => None,
            Self::Center => Some("center"),
            Self::End => Some("end"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BorderPreset {
    All,
    Outer,
    Horizontal,
    None,
}

impl BorderPreset {
    pub const fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Outer => "outer",
            Self::Horizontal => "horizontal",
            Self::None => "none",
        }
    }

    fn from_text(text: &str) -> Option<Self> {
        let known = [Self::Outer, Self::Horizontal, Self::None];
        let named = known.into_iter().find(|preset| preset.name() == text);
        (!text.is_empty()).then(|| named.unwrap_or(Self::All))
    }

    fn line(self, is_horizontal: bool, is_outer: bool) -> BorderLine {
        let is_drawn = match self {
            Self::All => true,
            Self::Outer => is_outer,
            Self::Horizontal => is_horizontal,
            Self::None => false,
        };
        if is_drawn {
            BorderLine::HAIRLINE
        } else {
            BorderLine::NONE
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShownParts {
    pub total_row: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub striped_rows: bool,
    pub striped_columns: bool,
}

impl ShownParts {
    pub fn shows(&self, part: TablePart) -> bool {
        match part {
            TablePart::Whole | TablePart::HeaderRow => true,
            TablePart::TotalRow => self.total_row,
            TablePart::FirstColumn => self.first_column,
            TablePart::LastColumn => self.last_column,
            TablePart::StripedRows => self.striped_rows,
            TablePart::StripedColumns => self.striped_columns,
        }
    }

    pub fn show(&mut self, part: TablePart, is_shown: bool) {
        match part {
            TablePart::Whole | TablePart::HeaderRow => {}
            TablePart::TotalRow => self.total_row = is_shown,
            TablePart::FirstColumn => self.first_column = is_shown,
            TablePart::LastColumn => self.last_column = is_shown,
            TablePart::StripedRows => self.striped_rows = is_shown,
            TablePart::StripedColumns => self.striped_columns = is_shown,
        }
    }

    pub fn from_text(text: &str) -> Self {
        let mut parts = Self::default();
        for part in text.split(' ').filter_map(TablePart::from_name) {
            parts.show(part, true);
        }
        parts
    }

    pub fn text(&self) -> String {
        let names: Vec<&str> = TablePart::ALL
            .into_iter()
            .filter(|part| !matches!(part, TablePart::Whole | TablePart::HeaderRow))
            .filter(|part| self.shows(*part))
            .map(TablePart::name)
            .collect();
        names.join(" ")
    }
}

impl Node {
    fn text_attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).and_then(Value::as_str)
    }

    pub fn own_shading(&self) -> Option<Shading> {
        self.text_attribute(attribute::SHADING)
            .and_then(Shading::from_text)
    }

    pub fn own_border(&self, side: CellSide) -> Option<BorderLine> {
        self.text_attribute(side.border_attribute())
            .and_then(BorderLine::from_text)
    }

    pub fn own_padding(&self) -> Option<CellPadding> {
        self.text_attribute(attribute::PADDING)
            .and_then(CellPadding::from_text)
    }

    pub fn vertical_alignment(&self) -> VerticalAlignment {
        match self.text_attribute(attribute::VERTICAL_ALIGNMENT) {
            Some("middle") => VerticalAlignment::Middle,
            Some("bottom") => VerticalAlignment::Bottom,
            _ => VerticalAlignment::Top,
        }
    }

    pub fn text_direction(&self) -> TextDirection {
        match self.text_attribute(attribute::TEXT_DIRECTION) {
            Some("up") => TextDirection::Upwards,
            Some("down") => TextDirection::Downwards,
            _ => TextDirection::Across,
        }
    }

    pub fn minimum_row_height(&self) -> f64 {
        let height = match self.attributes.get(attribute::ROW_HEIGHT) {
            Some(Value::String(text)) => text.parse().ok(),
            Some(Value::Number(number)) => number.as_f64(),
            _ => None,
        };
        height
            .filter(|height| *height > 0.0)
            .map_or(0.0, |height: f64| height.min(MAX_ROW_HEIGHT))
    }

    pub fn breaks_across_pages(&self) -> bool {
        self.attributes.get(attribute::ROW_BREAKS).is_some()
    }

    pub fn table_alignment(&self) -> TableAlignment {
        let known = [TableAlignment::Center, TableAlignment::End];
        let stored = self.text_attribute(attribute::TABLE_ALIGNMENT);
        known
            .into_iter()
            .find(|alignment| alignment.name() == stored)
            .unwrap_or_default()
    }

    pub fn table_indent(&self) -> f64 {
        let units = self.text_attribute(attribute::TABLE_INDENT);
        let units = units.and_then(|text| text.parse::<u32>().ok());
        let indent = f64::from(units.unwrap_or_default()) / INDENT_UNITS;
        indent.min(1.0 - NARROWEST_SHARE)
    }

    pub fn table_offset(&self, width: f64) -> f64 {
        let spare = (1.0 - width).max(0.0);
        match self.table_alignment() {
            TableAlignment::Start => self.table_indent().min(spare),
            TableAlignment::Center => spare / 2.0,
            TableAlignment::End => spare,
        }
    }

    pub fn border_preset(&self) -> Option<BorderPreset> {
        self.text_attribute(attribute::TABLE_BORDERS)
            .and_then(BorderPreset::from_text)
    }

    pub fn table_style_key(&self) -> &str {
        self.text_attribute(attribute::TABLE_STYLE)
            .unwrap_or_default()
    }

    pub fn shown_parts(&self) -> ShownParts {
        self.text_attribute(attribute::SHOWN_PARTS)
            .map(ShownParts::from_text)
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct TableLook<'a> {
    document: &'a Document,
    table: &'a Table,
    style: Arc<TableStyle>,
    shown: ShownParts,
    preset: Option<BorderPreset>,
    padding: CellPadding,
    header_rows: usize,
}

struct StyledLine {
    part: TablePart,
    line: BorderLine,
}

struct PartEdges {
    top: bool,
    right: bool,
    bottom: bool,
    left: bool,
}

impl PartEdges {
    fn line(&self, lines: &PartLines, side: CellSide) -> Option<BorderLine> {
        let (is_at_edge, at_edge) = match side {
            CellSide::Top => (self.top, lines.top),
            CellSide::Right => (self.right, lines.right),
            CellSide::Bottom => (self.bottom, lines.bottom),
            CellSide::Left => (self.left, lines.left),
        };
        if is_at_edge {
            at_edge
        } else if side.is_horizontal() {
            lines.inside_horizontal
        } else {
            lines.inside_vertical
        }
    }
}

impl Document {
    pub fn table_look<'a>(&'a self, table: &'a Table, styles: &TableStyles) -> TableLook<'a> {
        let node = self.node(table.id());
        let key = node.map(|node| node.table_style_key());
        TableLook {
            document: self,
            table,
            style: Arc::clone(styles.style(key.unwrap_or_default())),
            shown: node.map(|node| node.shown_parts()).unwrap_or_default(),
            preset: node.and_then(|node| node.border_preset()),
            padding: node.and_then(|node| node.own_padding()).unwrap_or_default(),
            header_rows: table.header_row_count(),
        }
    }
}

impl TableLook<'_> {
    pub(crate) fn table(&self) -> &Table {
        self.table
    }

    pub(crate) fn look_of_all_text(&self, cell: Id) -> Look {
        let texts = self.document.blocks_within(cell);
        let texts = texts.filter_map(|node| node.text());
        texts
            .flat_map(|text| text.runs())
            .map(|run| run.marks.look)
            .reduce(Look::shared_with)
            .unwrap_or_default()
    }

    pub fn style(&self) -> &TableStyle {
        &self.style
    }

    pub fn shown_parts(&self) -> ShownParts {
        self.shown
    }

    pub fn header_row_count(&self) -> usize {
        self.header_rows
    }

    pub fn padding_of(&self, cell: Id) -> CellPadding {
        self.document
            .node(cell)
            .and_then(|node| node.own_padding())
            .unwrap_or(self.padding)
    }

    pub fn shading_of(&self, cell: &TableCell) -> Option<ColorChoice> {
        let own = self.document.node(cell.id);
        match own.and_then(|node| node.own_shading()) {
            Some(shading) => shading.color(),
            None => self.styled_shading(cell.place),
        }
    }

    pub fn styled_shading(&self, place: CellPlace) -> Option<ColorChoice> {
        TablePart::ALL
            .into_iter()
            .rev()
            .filter_map(|part| Some((part, self.style.look(part).shading?)))
            .find(|(part, _)| self.edges_in(*part, place).is_some())
            .and_then(|(_, shading)| shading.color())
    }

    pub fn emphasis_at(&self, place: CellPlace) -> Look {
        let mut emphasis = Look::default();
        for part in TablePart::ALL {
            let look = self.style.look(part);
            if (look.bold || look.italic) && self.edges_in(part, place).is_some() {
                if look.bold {
                    emphasis |= Look::BOLD;
                }
                if look.italic {
                    emphasis |= Look::ITALIC;
                }
            }
        }
        emphasis
    }

    pub fn border_at(&self, place: CellPlace, side: CellSide) -> BorderLine {
        let beyond = side
            .beyond(place)
            .filter(|place| self.table.owner(*place).is_some());
        let own = self.own_border(Some(place), side);
        let other = self.own_border(beyond, side.opposite());
        let (earlier, later) = match side {
            CellSide::Top | CellSide::Left => (other, own),
            CellSide::Right | CellSide::Bottom => (own, other),
        };
        let chosen = if is_stronger(earlier, later) {
            earlier
        } else {
            later
        };
        if let Some(line) = chosen {
            return line;
        }
        match self.preset {
            Some(preset) => preset.line(side.is_horizontal(), beyond.is_none()),
            None => self.styled_border(place, beyond, side),
        }
    }

    fn own_border(&self, place: Option<CellPlace>, side: CellSide) -> Option<BorderLine> {
        let cell = self.table.owner(place?)?;
        self.document.node(cell.id)?.own_border(side)
    }

    fn styled_border(
        &self,
        place: CellPlace,
        beyond: Option<CellPlace>,
        side: CellSide,
    ) -> BorderLine {
        let here = self.styled_line(place, side);
        let there = beyond.and_then(|beyond| self.styled_line(beyond, side.opposite()));
        match (here, there) {
            (Some(here), Some(there)) => {
                let is_there = match (there.part as usize).cmp(&(here.part as usize)) {
                    Ordering::Greater => true,
                    Ordering::Less => false,
                    Ordering::Equal => is_stronger(Some(there.line), Some(here.line)),
                };
                if is_there { there.line } else { here.line }
            }
            (Some(only), None) | (None, Some(only)) => only.line,
            (None, None) => BorderLine::NONE,
        }
    }

    fn styled_line(&self, place: CellPlace, side: CellSide) -> Option<StyledLine> {
        TablePart::ALL.into_iter().rev().find_map(|part| {
            let edges = self.edges_in(part, place)?;
            let line = edges.line(&self.style.look(part).lines, side)?;
            Some(StyledLine { part, line })
        })
    }

    fn edges_in(&self, part: TablePart, place: CellPlace) -> Option<PartEdges> {
        if !self.shown.shows(part) {
            return None;
        }
        let CellPlace { row, column } = place;
        let header = self.header_rows;
        let last_row = self.table.row_count().checked_sub(1)?;
        let last_column = self.table.column_count().checked_sub(1)?;
        let has_total = self.shown.total_row && last_row >= header;
        let body_end = if has_total { last_row } else { last_row + 1 };
        let is_in_body = (header..body_end).contains(&row);
        let left = usize::from(self.shown.first_column);
        let right = if self.shown.last_column && last_column > 0 {
            last_column
        } else {
            last_column + 1
        };
        let across_rows = |top: usize, bottom: usize| PartEdges {
            top: row == top,
            right: column == last_column,
            bottom: row == bottom,
            left: column == 0,
        };
        let along_a_column = |top: usize, bottom: usize| PartEdges {
            top: row == top,
            right: true,
            bottom: row == bottom,
            left: true,
        };
        match part {
            TablePart::Whole => Some(across_rows(0, last_row)),
            TablePart::StripedColumns => {
                let is_between = (left..right).contains(&column);
                (is_in_body && is_between && (column - left).is_multiple_of(2))
                    .then(|| along_a_column(header, body_end - 1))
            }
            TablePart::StripedRows => {
                (is_in_body && (row - header).is_multiple_of(2)).then(|| across_rows(row, row))
            }
            TablePart::LastColumn => {
                (last_column > 0 && column == last_column).then(|| along_a_column(0, last_row))
            }
            TablePart::FirstColumn => (column == 0).then(|| along_a_column(0, last_row)),
            TablePart::TotalRow => {
                (has_total && row == last_row).then(|| across_rows(last_row, last_row))
            }
            TablePart::HeaderRow => (row < header).then(|| across_rows(0, header - 1)),
        }
    }
}

fn is_stronger(line: Option<BorderLine>, other: Option<BorderLine>) -> bool {
    let rank = |line: Option<BorderLine>| {
        let width = line.filter(|line| line.is_drawn()).map(|line| line.width);
        (line.is_some(), width)
    };
    rank(line) > rank(other)
}
