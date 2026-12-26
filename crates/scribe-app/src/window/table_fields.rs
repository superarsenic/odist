use super::fields::NumberKind;
use crate::editor::{TableValue, TableValues};
use scribe_core::{CellSide, TableAlignment, TextDirection};

const WHOLE_PAGE: f64 = 100.0;
const TALLEST_ROW: f64 = 1_000.0;
const WIDEST_PADDING: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub command: &'static str,
    pub label: &'static str,
}

const fn action(command: &'static str, label: &'static str) -> Action {
    Action { command, label }
}

pub const ACTIONS: [Action; 12] = [
    action("editor.table.rowAbove", "Row above"),
    action("editor.table.rowBelow", "Row below"),
    action("editor.table.columnBefore", "Column before"),
    action("editor.table.columnAfter", "Column after"),
    action("editor.table.merge", "Merge cells"),
    action("editor.table.split", "Unmerge"),
    action("editor.table.divide", "Split cell…"),
    action("editor.table.headerRow", "Header row"),
    action("editor.table.deleteRow", "Delete row"),
    action("editor.table.deleteColumn", "Delete column"),
    action("editor.table.caption", "Caption"),
    action("editor.table.delete", "Delete table"),
];

pub const PLACES: [(&str, TableAlignment); 3] = [
    ("Left", TableAlignment::Start),
    ("Centre", TableAlignment::Center),
    ("Right", TableAlignment::End),
];

pub const TURNS: [(&str, TextDirection); 3] = [
    ("Across", TextDirection::Across),
    ("Upwards", TextDirection::Upwards),
    ("Downwards", TextDirection::Downwards),
];

pub const PARTS: [(&str, &str); 6] = [
    ("Header row", "editor.table.headerRow"),
    ("Total row", "editor.table.totalRow"),
    ("Striped rows", "editor.table.stripedRows"),
    ("Striped columns", "editor.table.stripedColumns"),
    ("First column", "editor.table.firstColumn"),
    ("Last column", "editor.table.lastColumn"),
];

pub fn chosen_in<T: PartialEq>(choices: &[(&str, T)], value: T) -> usize {
    let chosen = choices.iter().position(|(_, choice)| *choice == value);
    chosen.unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Rows,
    Contents,
    Style,
    Size,
    Borders,
    Shading,
    Padding,
}

impl Section {
    pub const ALL: [Self; 7] = [
        Self::Rows,
        Self::Contents,
        Self::Style,
        Self::Size,
        Self::Borders,
        Self::Shading,
        Self::Padding,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Rows => "ROWS AND COLUMNS",
            Self::Contents => "CELL CONTENTS",
            Self::Style => "STYLE",
            Self::Size => "SIZE AND POSITION",
            Self::Borders => "BORDERS",
            Self::Shading => "SHADING",
            Self::Padding => "SPACE AROUND THE TEXT",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    Width,
    Indent,
    ColumnWidth,
    RowHeight,
    Padding(CellSide),
}

impl Number {
    pub const PLACE: &'static str = "table-";
    pub const PADDING: [Self; 4] = [
        Self::Padding(CellSide::Top),
        Self::Padding(CellSide::Bottom),
        Self::Padding(CellSide::Left),
        Self::Padding(CellSide::Right),
    ];
    pub const ALL: [Self; 8] = [
        Self::Width,
        Self::Indent,
        Self::ColumnWidth,
        Self::RowHeight,
        Self::PADDING[0],
        Self::PADDING[1],
        Self::PADDING[2],
        Self::PADDING[3],
    ];

    pub fn kind(self, values: Option<&TableValues>) -> NumberKind {
        let available = values.map_or(WHOLE_PAGE, |values| values.available);
        let length = |label, least, most| NumberKind {
            label,
            least,
            most,
            step: 1.0,
            decimals: 1,
            unit: "mm",
        };
        match self {
            Self::Width => length("Width", 1.0, available),
            Self::Indent => length("Indent from left", 0.0, available),
            Self::ColumnWidth => length("Column width", 1.0, available),
            Self::RowHeight => length("Least row height", 0.0, TALLEST_ROW),
            Self::Padding(side) => NumberKind {
                label: match side {
                    CellSide::Top => "Top",
                    CellSide::Bottom => "Bottom",
                    CellSide::Left => "Left",
                    CellSide::Right => "Right",
                },
                least: 0.0,
                most: WIDEST_PADDING,
                step: 0.25,
                decimals: 2,
                unit: "pt",
            },
        }
    }

    pub const fn shown(self, values: &TableValues) -> f64 {
        match self {
            Self::Width => values.width,
            Self::Indent => values.indent,
            Self::ColumnWidth => values.column_width,
            Self::RowHeight => values.row_height,
            Self::Padding(CellSide::Top) => values.padding.top,
            Self::Padding(CellSide::Bottom) => values.padding.bottom,
            Self::Padding(CellSide::Left) => values.padding.left,
            Self::Padding(CellSide::Right) => values.padding.right,
        }
    }

    pub const fn value(self, number: f64) -> TableValue {
        match self {
            Self::Width => TableValue::Width(number),
            Self::Indent => TableValue::Indent(number),
            Self::ColumnWidth => TableValue::ColumnWidth(number),
            Self::RowHeight => TableValue::RowHeight(number),
            Self::Padding(side) => TableValue::Padding(side, number),
        }
    }

    pub fn is_enabled(self, values: &TableValues) -> bool {
        self != Self::Indent || values.alignment == TableAlignment::Start
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scribe_commands::Command;

    #[test]
    fn every_action_is_a_known_command() {
        for action in ACTIONS {
            assert!(Command::find(action.command).is_some(), "{action:?}");
        }
        for (_, command) in PARTS {
            assert!(Command::find(command).is_some(), "{command}");
        }
    }
}
