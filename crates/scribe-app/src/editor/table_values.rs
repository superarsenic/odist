use super::notice::Refusal;
use super::page::Page;
use crate::borders::{BorderEdit, BorderLine, Edges, LineKind, Rgb, SharedLook};
use scribe_core::edit::{self, BorderEdges};
use scribe_core::style::{self, LineStyle, TableStyle};
use scribe_core::{
    CellPadding, CellSide, ColorChoice, Selection, TableAlignment, TableCell, TextDirection,
    attribute, is_formula, stored_formula,
};

const MILLIMETRES_PER_POINT: f64 = 25.4 / 72.0;
const WIDTH_OF_HAIRLINES: f64 = 0.75;

const EDGES: [(Edges, BorderEdges); 6] = [
    (Edges::TOP, BorderEdges::TOP),
    (Edges::RIGHT, BorderEdges::RIGHT),
    (Edges::BOTTOM, BorderEdges::BOTTOM),
    (Edges::LEFT, BorderEdges::LEFT),
    (Edges::INSIDE_HORIZONTAL, BorderEdges::INSIDE_HORIZONTAL),
    (Edges::INSIDE_VERTICAL, BorderEdges::INSIDE_VERTICAL),
];

const LINES: [(LineKind, LineStyle); 5] = [
    (LineKind::NoLine, LineStyle::None),
    (LineKind::Solid, LineStyle::Solid),
    (LineKind::Dashed, LineStyle::Dashed),
    (LineKind::Dotted, LineStyle::Dotted),
    (LineKind::Double, LineStyle::Double),
];

#[derive(Clone, Debug, PartialEq)]
pub struct TableValues {
    pub available: f64,
    pub width: f64,
    pub alignment: TableAlignment,
    pub indent: f64,
    pub column_width: f64,
    pub row_height: f64,
    pub breaks_across_pages: bool,
    pub shading: Option<ColorChoice>,
    pub padding: CellPadding,
    pub direction: TextDirection,
    pub formula: String,
    pub can_hold_formula: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TableValue {
    Width(f64),
    Indent(f64),
    ColumnWidth(f64),
    RowHeight(f64),
    Padding(CellSide, f64),
    Shading(Option<ColorChoice>),
    Style(String),
    Formula(String),
}

pub fn can_be_formula(typed: &str) -> bool {
    let stored = stored_formula(typed);
    stored.is_empty() || is_formula(&stored)
}

fn edges_in_document(edges: Edges) -> BorderEdges {
    let chosen = EDGES.iter().filter(|(edge, _)| edges.contains(*edge));
    chosen.fold(BorderEdges::NONE, |all, (_, edge)| all | *edge)
}

fn line_from_document(line: style::BorderLine) -> BorderLine {
    let known = LINES.iter().find(|(_, style)| *style == line.style);
    BorderLine {
        kind: known.map_or(LineKind::NoLine, |(kind, _)| *kind),
        width: line.width,
        color: line.color.map(|color| {
            let [red, green, blue] = [color.red, color.green, color.blue].map(u32::from);
            Rgb(red << 16 | green << 8 | blue)
        }),
    }
}

fn line_in_document(line: BorderLine) -> style::BorderLine {
    let known = LINES.iter().find(|(kind, _)| *kind == line.kind);
    style::BorderLine {
        style: known.map_or(LineStyle::None, |(_, style)| *style),
        width: line.width,
        color: line.color.map(|Rgb(code)| {
            let [_, red, green, blue] = code.to_be_bytes();
            scribe_core::Rgb { red, green, blue }
        }),
    }
}

fn with_visible_width(line: BorderLine) -> BorderLine {
    let is_hairline = line.kind != LineKind::NoLine && line.width == 0.0;
    BorderLine {
        width: if is_hairline {
            WIDTH_OF_HAIRLINES
        } else {
            line.width
        },
        ..line
    }
}

impl Page {
    pub fn has_selected_cells(&self) -> bool {
        !self.document().selected_cells(self.selection()).is_empty()
    }

    pub fn is_in_table(&self) -> bool {
        self.document().table_around(self.selection()).is_some()
    }

    pub fn table_values(&self) -> Option<TableValues> {
        let (document, selection) = (self.document(), self.selection());
        let table = document.table_around(selection)?;
        let node = document.node(table.id())?;
        let cell = self.leading_cell(selection)?;
        let look = document.table_look(&table, self.styles().tables());
        let shares = document.column_shares(&table);
        let available = self.millimetres_across_table()?;
        let row = table.row_id(cell.place.row);
        let row = row.and_then(|row| document.node(row));
        Some(TableValues {
            available,
            width: shares.iter().sum::<f64>() * available,
            alignment: node.table_alignment(),
            indent: node.table_indent() * available,
            column_width: shares.get(cell.place.column).copied()? * available,
            row_height: row.map_or(0.0, |row| row.minimum_row_height()) * MILLIMETRES_PER_POINT,
            breaks_across_pages: edit::rows_break_across_pages(document, selection),
            shading: look.shading_of(&cell),
            padding: look.padding_of(cell.id),
            direction: document.node(cell.id)?.text_direction(),
            formula: edit::formula_at(document, selection)
                .map_or_else(String::new, |formula| format!("={formula}")),
            can_hold_formula: edit::can_hold_formula(document, selection),
        })
    }

    pub fn table_style(&self) -> Option<String> {
        let document = self.document();
        let table = document.table_around(self.selection())?;
        let node = document.node(table.id())?;
        Some(node.table_style_key().to_owned())
    }

    pub fn look_as_style(&self) -> Option<TableStyle> {
        let document = self.document();
        let table = document.table_around(self.selection())?;
        let look = document.table_look(&table, self.styles().tables());
        Some(look.to_style())
    }

    pub fn set_in_table(&mut self, value: TableValue) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let share = |millimetres: f64| {
            let across = self.millimetres_across_table();
            across.map(|across| millimetres / across)
        };
        let edit = match value {
            TableValue::Width(width) => {
                let Some(width) = share(width) else {
                    return Ok(());
                };
                self.moved_table(|position| position.width = width)
            }
            TableValue::Indent(indent) => {
                let Some(indent) = share(indent) else {
                    return Ok(());
                };
                self.moved_table(|position| position.indent = indent)
            }
            TableValue::ColumnWidth(width) => {
                let Some(width) = share(width) else {
                    return Ok(());
                };
                edit::set_column_width(document, selection, width)
            }
            TableValue::RowHeight(height) => {
                edit::set_selected_row_heights(document, selection, height / MILLIMETRES_PER_POINT)
            }
            TableValue::Padding(side, points) => {
                let Some(padding) = self.table_values().map(|values| values.padding) else {
                    return Ok(());
                };
                let padding = with_side(padding, side, points);
                let stored = (padding != CellPadding::default()).then(|| padding.text().into());
                let name = attribute::PADDING;
                edit::set_cell_attribute(document, selection, name, stored.as_ref())
            }
            TableValue::Shading(color) => {
                edit::set_cell_shading(document, selection, color, self.styles().tables())
            }
            TableValue::Style(key) => {
                edit::apply_table_style(document, selection, &key, self.styles().tables())
            }
            TableValue::Formula(typed) => edit::set_formula(document, selection, &typed),
        };
        self.commit(edit)
    }

    pub fn shared_borders(&self, edges: Edges) -> Option<SharedLook> {
        self.is_in_table().then(|| {
            let styles = self.styles().tables();
            let edges = edges_in_document(edges);
            let lines = edit::borders_of(self.document(), self.selection(), edges, styles);
            let lines = lines.into_iter().map(line_from_document);
            SharedLook::of(lines.map(with_visible_width))
        })
    }

    pub fn draw_borders(&mut self, drawn: BorderEdit) -> Result<(), Refusal> {
        let edit = edit::change_borders(
            self.document(),
            self.selection(),
            edges_in_document(drawn.edges),
            self.styles().tables(),
            |line| {
                let line = line_from_document(line);
                line_in_document(drawn.change.apply(line, drawn.pen))
            },
        );
        self.commit(edit)
    }

    fn leading_cell(&self, selection: Selection) -> Option<TableCell> {
        let document = self.document();
        let selected = document.selected_cells(selection).first().copied();
        selected.or_else(|| {
            let table = document.table_around(selection)?;
            document.cell_holding(&table, selection.caret.node).copied()
        })
    }

    fn millimetres_across_table(&self) -> Option<f64> {
        let table = self.document().table_around(self.selection())?.id();
        let points = self.layout().points_across(table)?;
        Some(points * MILLIMETRES_PER_POINT)
    }
}

fn with_side(padding: CellPadding, side: CellSide, points: f64) -> CellPadding {
    let mut changed = padding;
    match side {
        CellSide::Top => changed.top = points,
        CellSide::Right => changed.right = points,
        CellSide::Bottom => changed.bottom = points,
        CellSide::Left => changed.left = points,
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_picker_has_its_line_in_the_document() {
        for (kind, _) in LINES {
            let line = BorderLine {
                kind,
                width: 1.5,
                color: Some(Rgb(0x12_34_56)),
            };
            assert_eq!(line_from_document(line_in_document(line)), line);
        }
        assert_eq!(edges_in_document(Edges::ALL), BorderEdges::ALL);
        assert_eq!(edges_in_document(Edges::OUTSIDE), BorderEdges::OUTSIDE);
        assert_eq!(edges_in_document(Edges::NONE), BorderEdges::NONE);
    }

    #[test]
    fn an_unfinished_formula_is_told_from_a_finished_one() {
        assert!(can_be_formula("=sum(above)"));
        assert!(can_be_formula(""));
        assert!(!can_be_formula("=sum("));
    }
}
