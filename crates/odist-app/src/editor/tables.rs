use super::notice::Refusal;
use super::page::Page;
use odist_commands::Condition;
use odist_core::edit::{self, Side, SortOrder, TablePosition};
use odist_core::style::TablePart;
use odist_core::{
    BorderPreset, ColorChoice, NamedColor, Node, Position, Selection, TableAlignment, TableExtent,
    TextDirection, Transaction, VerticalAlignment, attribute,
};
use odist_interchange::{Paste, PasteContent, PasteLook};
use odist_text::WordOrder;

const WHOLE_WIDTH: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableSize {
    pub rows: usize,
    pub columns: usize,
}

impl TableSize {
    pub const OF_A_NEW_TABLE: Self = Self {
        rows: 3,
        columns: 3,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableCommand {
    Insert(TableSize),
    Divide(TableSize),
    PasteNested,
    FromText,
    ToText,
    InsertRows(Side),
    InsertColumns(Side),
    Duplicate(TableExtent),
    MoveRows(Side),
    MoveColumns(Side),
    DeleteRows,
    DeleteColumns,
    Delete,
    Select(TableExtent),
    NextCell,
    PreviousCell,
    HeaderRow,
    RowBreaks,
    DistributeColumns,
    DistributeRows,
    ResetSizes,
    FitContent,
    FitPage,
    Place(TableAlignment),
    Merge,
    Split,
    Sort(SortOrder),
    Sum,
    Caption,
    SplitTable,
    JoinTables,
    AlignText(VerticalAlignment),
    TurnText(TextDirection),
    Borders(BorderPreset),
    Shade(Option<NamedColor>),
    Show(TablePart),
    Style(&'static str),
}

const COMMANDS: [(&str, TableCommand); 54] = [
    ("insert", TableCommand::Insert(TableSize::OF_A_NEW_TABLE)),
    ("pasteNested", TableCommand::PasteNested),
    ("fromText", TableCommand::FromText),
    ("toText", TableCommand::ToText),
    ("rowAbove", TableCommand::InsertRows(Side::Before)),
    ("rowBelow", TableCommand::InsertRows(Side::After)),
    ("columnBefore", TableCommand::InsertColumns(Side::Before)),
    ("columnAfter", TableCommand::InsertColumns(Side::After)),
    ("duplicateRow", TableCommand::Duplicate(TableExtent::Row)),
    (
        "duplicateColumn",
        TableCommand::Duplicate(TableExtent::Column),
    ),
    ("moveRowUp", TableCommand::MoveRows(Side::Before)),
    ("moveRowDown", TableCommand::MoveRows(Side::After)),
    ("moveColumnLeft", TableCommand::MoveColumns(Side::Before)),
    ("moveColumnRight", TableCommand::MoveColumns(Side::After)),
    ("deleteRow", TableCommand::DeleteRows),
    ("deleteColumn", TableCommand::DeleteColumns),
    ("delete", TableCommand::Delete),
    ("selectCell", TableCommand::Select(TableExtent::Cell)),
    ("selectRow", TableCommand::Select(TableExtent::Row)),
    ("selectColumn", TableCommand::Select(TableExtent::Column)),
    ("selectTable", TableCommand::Select(TableExtent::Table)),
    ("nextCell", TableCommand::NextCell),
    ("previousCell", TableCommand::PreviousCell),
    ("headerRow", TableCommand::HeaderRow),
    ("rowBreaks", TableCommand::RowBreaks),
    ("distributeColumns", TableCommand::DistributeColumns),
    ("distributeRows", TableCommand::DistributeRows),
    ("fitContent", TableCommand::FitContent),
    ("resetSizes", TableCommand::ResetSizes),
    ("fitPage", TableCommand::FitPage),
    ("placeLeft", TableCommand::Place(TableAlignment::Start)),
    ("placeCenter", TableCommand::Place(TableAlignment::Center)),
    ("placeRight", TableCommand::Place(TableAlignment::End)),
    ("merge", TableCommand::Merge),
    ("split", TableCommand::Split),
    ("sortAscending", TableCommand::Sort(SortOrder::Ascending)),
    ("sortDescending", TableCommand::Sort(SortOrder::Descending)),
    ("sum", TableCommand::Sum),
    ("caption", TableCommand::Caption),
    ("splitTable", TableCommand::SplitTable),
    ("joinTables", TableCommand::JoinTables),
    ("alignTop", TableCommand::AlignText(VerticalAlignment::Top)),
    (
        "alignMiddle",
        TableCommand::AlignText(VerticalAlignment::Middle),
    ),
    (
        "alignBottom",
        TableCommand::AlignText(VerticalAlignment::Bottom),
    ),
    ("textAcross", TableCommand::TurnText(TextDirection::Across)),
    ("textUp", TableCommand::TurnText(TextDirection::Upwards)),
    ("textDown", TableCommand::TurnText(TextDirection::Downwards)),
    ("shade.none", TableCommand::Shade(None)),
    ("style.simple", TableCommand::Style("")),
    ("totalRow", TableCommand::Show(TablePart::TotalRow)),
    ("stripedRows", TableCommand::Show(TablePart::StripedRows)),
    (
        "stripedColumns",
        TableCommand::Show(TablePart::StripedColumns),
    ),
    ("firstColumn", TableCommand::Show(TablePart::FirstColumn)),
    ("lastColumn", TableCommand::Show(TablePart::LastColumn)),
];

const BORDER_PRESETS: [BorderPreset; 4] = [
    BorderPreset::All,
    BorderPreset::Outer,
    BorderPreset::Horizontal,
    BorderPreset::None,
];

impl TableCommand {
    pub fn called(id: &str) -> Option<Self> {
        let name = id.strip_prefix("editor.table.")?;
        if let Some((_, command)) = COMMANDS.iter().find(|(known, _)| *known == name) {
            return Some(*command);
        }
        if let Some(color) = name.strip_prefix("shade.") {
            return NamedColor::from_name(color).map(|color| Self::Shade(Some(color)));
        }
        if let Some(preset) = name.strip_prefix("borders.") {
            let mut presets = BORDER_PRESETS.into_iter();
            let preset = presets.find(|known| known.name() == preset);
            return preset.map(Self::Borders);
        }
        let key = name.strip_prefix("style.")?;
        let style = odist_core::style::built_in_table_styles()
            .iter()
            .find(|style| style.key == key && !key.is_empty());
        style.map(|style| Self::Style(&style.key))
    }
}

impl Page {
    pub(super) fn meets_in_table(&self, condition: Condition) -> bool {
        let (document, selection) = (self.document(), self.selection());
        let is_inside = || document.table_at(selection.caret.node).is_some();
        match condition {
            Condition::InTable => is_inside(),
            Condition::CanHoldTable => edit::can_hold_table(document, selection),
            Condition::CanNestTable => is_inside() && edit::can_hold_table(document, selection),
            Condition::CanBecomeTable => edit::can_convert_to_table(document, selection),
            Condition::CanMergeCells => edit::can_merge_cells(document, selection),
            Condition::CanSplitCell => edit::can_split_cell(document, selection),
            Condition::CanSortRows => edit::can_sort_rows(document, selection),
            Condition::CanHoldFormula => edit::can_hold_formula(document, selection),
            Condition::HasTable => document.table_around(selection).is_some(),
            Condition::CanSplitTable => edit::can_split_table(document, selection),
            Condition::CanJoinTables => edit::can_join_tables(document, selection),
            _ => false,
        }
    }

    pub(super) fn run_in_table(&mut self, command: TableCommand) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let styles = self.styles().tables();
        let edit = match command {
            TableCommand::PasteNested | TableCommand::Sort(_) => return Ok(()),
            TableCommand::NextCell => return self.go_to_next_cell(true),
            TableCommand::PreviousCell => {
                self.go_to_cell(false);
                return Ok(());
            }
            TableCommand::DistributeRows => return self.make_rows_equally_tall(),
            TableCommand::FitContent => return self.fit_table_to_content(),
            TableCommand::Select(extent) => {
                self.select(document.extend_in_table(selection, extent));
                return Ok(());
            }
            TableCommand::Insert(TableSize { rows, columns }) => {
                edit::insert_table(document, selection, rows, columns)
            }
            TableCommand::Divide(TableSize { rows, columns }) => {
                edit::divide_cell(document, selection, rows, columns)
            }
            TableCommand::FromText => edit::text_to_table(document, selection),
            TableCommand::ToText => edit::table_to_text(document, selection),
            TableCommand::InsertRows(side) => edit::insert_table_rows(document, selection, side),
            TableCommand::InsertColumns(side) => {
                edit::insert_table_columns(document, selection, side)
            }
            TableCommand::Duplicate(extent) => {
                edit::duplicate_table_part(document, selection, extent)
            }
            TableCommand::MoveRows(side) => edit::move_table_rows(document, selection, side),
            TableCommand::MoveColumns(side) => edit::move_table_columns(document, selection, side),
            TableCommand::DeleteRows => edit::delete_table_rows(document, selection),
            TableCommand::DeleteColumns => edit::delete_table_columns(document, selection),
            TableCommand::Delete => edit::delete_table(document, selection),
            TableCommand::HeaderRow => edit::toggle_header_rows(document, selection),
            TableCommand::RowBreaks => edit::toggle_row_breaks(document, selection),
            TableCommand::DistributeColumns => edit::distribute_columns(document, selection),
            TableCommand::ResetSizes => edit::reset_table_sizes(document, selection),
            TableCommand::FitPage => self.moved_table(|position| position.width = WHOLE_WIDTH),
            TableCommand::Place(alignment) => {
                self.moved_table(|position| position.alignment = alignment)
            }
            TableCommand::Merge => edit::merge_cells(document, selection),
            TableCommand::Split => edit::split_cell(document, selection),
            TableCommand::Sum => edit::sum_cells(document, selection),
            TableCommand::Caption => edit::add_table_caption(document, selection),
            TableCommand::SplitTable => edit::split_table(document, selection),
            TableCommand::JoinTables => edit::join_tables(document, selection),
            TableCommand::AlignText(alignment) => {
                let value = alignment.name().map(Into::into);
                let name = attribute::VERTICAL_ALIGNMENT;
                edit::set_cell_attribute(document, selection, name, value.as_ref())
            }
            TableCommand::TurnText(direction) => {
                let value = direction.name().map(Into::into);
                let name = attribute::TEXT_DIRECTION;
                edit::set_cell_attribute(document, selection, name, value.as_ref())
            }
            TableCommand::Borders(preset) => {
                let preset = Some(preset).filter(|preset| *preset != BorderPreset::All);
                edit::apply_border_preset(document, selection, preset)
            }
            TableCommand::Shade(color) => {
                let color = color.map(ColorChoice::Named);
                edit::set_cell_shading(document, selection, color, styles)
            }
            TableCommand::Show(part) => {
                let is_shown = self.table_node().is_some_and(|table| {
                    let parts = table.shown_parts();
                    parts.shows(part)
                });
                edit::show_table_part(document, selection, part, !is_shown)
            }
            TableCommand::Style(key) => edit::apply_table_style(document, selection, key, styles),
        };
        self.commit(edit)
    }

    pub fn is_on_in_table(&self, command: TableCommand) -> bool {
        let (document, selection) = (self.document(), self.selection());
        let table = |is_on: &dyn Fn(&Node) -> bool| self.table_node().is_some_and(is_on);
        let cell = |is_on: &dyn Fn(&Node) -> bool| self.cell_node().is_some_and(is_on);
        match command {
            TableCommand::HeaderRow => edit::has_header_row(document, selection),
            TableCommand::RowBreaks => edit::rows_break_across_pages(document, selection),
            TableCommand::Place(alignment) => table(&|table| table.table_alignment() == alignment),
            TableCommand::Show(part) => table(&|table| table.shown_parts().shows(part)),
            TableCommand::Style(key) => table(&|table| table.table_style_key() == key),
            TableCommand::AlignText(alignment) => {
                cell(&|cell| cell.vertical_alignment() == alignment)
            }
            TableCommand::TurnText(direction) => cell(&|cell| cell.text_direction() == direction),
            _ => false,
        }
    }

    fn table_node(&self) -> Option<&Node> {
        let table = self.document().table_around(self.selection())?;
        self.document().node(table.id()).map(AsRef::as_ref)
    }

    fn cell_node(&self) -> Option<&Node> {
        let document = self.document();
        let table = document.table_around(self.selection())?;
        let cell = document.cell_holding(&table, self.selection().caret.node)?;
        document.node(cell.id).map(AsRef::as_ref)
    }

    pub(super) fn moved_table(&self, change: impl FnOnce(&mut TablePosition)) -> Transaction {
        let (document, selection) = (self.document(), self.selection());
        let mut position = TablePosition::default();
        if let Some((table, node)) = document.table_around(selection).zip(self.table_node()) {
            position = TablePosition {
                width: document.column_shares(&table).iter().sum(),
                alignment: node.table_alignment(),
                indent: node.table_indent(),
            };
        }
        change(&mut position);
        edit::set_table_position(document, selection, position)
    }

    fn make_rows_equally_tall(&mut self) -> Result<(), Refusal> {
        let selection = self.selection();
        let rows = edit::selected_rows(self.document(), selection);
        let Some(height) = self.layout_mut().tallest_row(&rows) else {
            return Ok(());
        };
        let edit = edit::set_row_heights(self.document(), selection, &rows, height);
        self.commit(edit)
    }

    fn fit_table_to_content(&mut self) -> Result<(), Refusal> {
        let selection = self.selection();
        let table = self.document().table_around(selection);
        let Some(table) = table.map(|table| table.id()) else {
            return Ok(());
        };
        let Some(shares) = self.layout_mut().shares_fitting_content(table) else {
            return Ok(());
        };
        let edit = edit::set_column_shares(self.document(), selection, table, &shares);
        self.commit(edit)
    }

    fn go_to_cell(&mut self, forward: bool) -> bool {
        let document = self.document();
        let caret = self.selection().caret.node;
        let end = document.table_at(caret).and_then(|table| {
            let here = document.cell_holding(&table, caret)?.id;
            let there = if forward {
                table.next_cell(here)?
            } else {
                table.previous_cell(here)?
            };
            document.end_of_cell(there.id)
        });
        if let Some(end) = end {
            self.select(Selection::at(end));
        }
        end.is_some()
    }

    pub(super) fn go_to_next_cell(&mut self, may_add_row: bool) -> Result<(), Refusal> {
        if self.go_to_cell(true) || !may_add_row {
            return Ok(());
        }
        let caret = self.selection().caret.node;
        if let Some(next) = edit::place_after_field(self.document(), caret) {
            self.put_caret(next, false);
            return Ok(());
        }
        let document = self.document();
        let last_row = document
            .table_at(self.selection().caret.node)
            .and_then(|table| {
                let row = table.row_count().checked_sub(1)?;
                document.start_of_cell(table.cells_of_row(row).first()?.id)
            });
        let Some(start) = last_row else {
            return Ok(());
        };
        self.add_row_below(start)
    }

    fn add_row_below(&mut self, start: Position) -> Result<(), Refusal> {
        let edit = edit::insert_table_row(self.document(), Selection::at(start), Side::After);
        self.commit(Transaction {
            selection_before: Some(self.selection()),
            ..edit
        })
    }

    pub(super) fn sort_rows(&mut self, order: SortOrder, words: &WordOrder) -> Result<(), Refusal> {
        let compare = |one: &str, other: &str| words.compare(one, other);
        let edit = edit::sort_table_rows(self.document(), self.selection(), order, &compare);
        self.commit(edit)
    }

    pub(super) fn paste_nested(&mut self, paste: &Paste) -> Result<(), Refusal> {
        let cells = match &paste.mine {
            PasteContent::Fragment(fragment) => Some(fragment.clone()),
            PasteContent::Text(text) => edit::table_from_tabs(text),
        };
        let Some(cells) = cells else {
            return self.paste(paste, PasteLook::Plain);
        };
        let edit = edit::paste_nested(self.document(), self.selection(), &cells);
        self.commit_pasted(edit)
    }
}
