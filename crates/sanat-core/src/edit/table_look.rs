use super::builder::Builder;
use crate::style::{BorderLine, Shading, TablePart, TableStyles};
use crate::{
    BorderPreset, CellArea, CellPlace, CellSide, ColorChoice, Document, Selection, ShownParts,
    Table, TableCell, Transaction, attribute,
};
use serde_json::Value;
use std::ops::{BitOr, BitOrAssign};

pub(super) const IS_SET: &str = "true";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BorderEdges(u8);

impl BorderEdges {
    pub const NONE: Self = Self(0);
    pub const TOP: Self = Self(1);
    pub const RIGHT: Self = Self(1 << 1);
    pub const BOTTOM: Self = Self(1 << 2);
    pub const LEFT: Self = Self(1 << 3);
    pub const INSIDE_HORIZONTAL: Self = Self(1 << 4);
    pub const INSIDE_VERTICAL: Self = Self(1 << 5);
    pub const OUTSIDE: Self = Self(0b00_1111);
    pub const ALL: Self = Self(0b11_1111);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    const fn at(side: CellSide, is_outside: bool) -> Self {
        match side {
            CellSide::Top if is_outside => Self::TOP,
            CellSide::Right if is_outside => Self::RIGHT,
            CellSide::Bottom if is_outside => Self::BOTTOM,
            CellSide::Left if is_outside => Self::LEFT,
            CellSide::Top | CellSide::Bottom => Self::INSIDE_HORIZONTAL,
            CellSide::Left | CellSide::Right => Self::INSIDE_VERTICAL,
        }
    }

    fn drawn_by(preset: Option<BorderPreset>) -> Self {
        match preset {
            Some(BorderPreset::None) => Self::NONE,
            Some(BorderPreset::Outer) => Self::OUTSIDE,
            Some(BorderPreset::Horizontal) => Self::TOP | Self::BOTTOM | Self::INSIDE_HORIZONTAL,
            Some(BorderPreset::All) | None => Self::ALL,
        }
    }
}

impl BitOr for BorderEdges {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for BorderEdges {
    fn bitor_assign(&mut self, other: Self) {
        *self = *self | other;
    }
}

struct CellEdge {
    cell: TableCell,
    place: CellPlace,
    side: CellSide,
    kind: BorderEdges,
}

fn edges_of(cell: TableCell, area: CellArea) -> impl Iterator<Item = CellEdge> {
    let CellPlace { row, column } = cell.place;
    let (last_row, last_column) = (cell.end_row() - 1, cell.end_column() - 1);
    let edge = move |side, is_outside, row, column| CellEdge {
        cell,
        place: CellPlace { row, column },
        side,
        kind: BorderEdges::at(side, is_outside),
    };
    let across = (column..=last_column).flat_map(move |column| {
        [
            edge(CellSide::Top, row == area.top, row, column),
            edge(CellSide::Bottom, last_row == area.bottom, last_row, column),
        ]
    });
    let along = (row..=last_row).flat_map(move |row| {
        [
            edge(CellSide::Left, column == area.left, row, column),
            edge(CellSide::Right, last_column == area.right, row, last_column),
        ]
    });
    across.chain(along)
}

fn selected_edges(
    document: &Document,
    table: &Table,
    selection: Selection,
    edges: BorderEdges,
) -> impl Iterator<Item = CellEdge> {
    let area = document.selected_area(table, selection);
    let cells = table.cells_in(area).into_iter();
    cells
        .flat_map(move |cell| edges_of(cell, area))
        .filter(move |edge| edges.contains(edge.kind))
}

impl CellEdge {
    fn covers(&self, neighbour: &TableCell) -> bool {
        let cell = &self.cell;
        if self.side.is_horizontal() {
            neighbour.place.column >= cell.place.column
                && neighbour.end_column() <= cell.end_column()
        } else {
            neighbour.place.row >= cell.place.row && neighbour.end_row() <= cell.end_row()
        }
    }

    fn write(&self, builder: &mut Builder, table: &Table, line: Option<BorderLine>) {
        let text = line.map(|line| Value::from(line.text()));
        builder.set_attribute(self.cell.id, self.side.border_attribute(), text.clone());
        let beyond = self.side.beyond(self.place);
        let neighbour = beyond.and_then(|place| table.owner(place));
        if let Some(neighbour) = neighbour.filter(|neighbour| self.covers(neighbour)) {
            let side = self.side.opposite();
            builder.set_attribute(neighbour.id, side.border_attribute(), text);
        }
    }
}

pub fn set_cell_attribute(
    document: &Document,
    selection: Selection,
    name: &str,
    value: Option<&Value>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(table) = document.table_around(selection) {
        for cell in table.cells_in(document.selected_area(&table, selection)) {
            builder.set_attribute(cell.id, name, value.cloned());
        }
    }
    builder.finish_keeping_selection()
}

pub fn set_table_attribute(
    document: &Document,
    selection: Selection,
    name: &str,
    value: Option<Value>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(table) = document.table_around(selection) {
        builder.set_attribute(table.id(), name, value);
    }
    builder.finish_keeping_selection()
}

pub fn set_borders(
    document: &Document,
    selection: Selection,
    edges: BorderEdges,
    line: Option<BorderLine>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(table) = document.table_around(selection) {
        for edge in selected_edges(document, &table, selection, edges) {
            edge.write(&mut builder, &table, line);
        }
    }
    builder.finish_keeping_selection()
}

pub fn change_borders(
    document: &Document,
    selection: Selection,
    edges: BorderEdges,
    styles: &TableStyles,
    change: impl Fn(BorderLine) -> BorderLine,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(table) = document.table_around(selection) {
        let look = document.table_look(&table, styles);
        for edge in selected_edges(document, &table, selection, edges) {
            let drawn = look.border_at(edge.place, edge.side);
            let changed = change(drawn);
            if changed != drawn {
                edge.write(&mut builder, &table, Some(changed));
            }
        }
    }
    builder.finish_keeping_selection()
}

pub fn borders_of(
    document: &Document,
    selection: Selection,
    edges: BorderEdges,
    styles: &TableStyles,
) -> Vec<BorderLine> {
    let mut lines = Vec::new();
    if let Some(table) = document.table_around(selection) {
        let look = document.table_look(&table, styles);
        for edge in selected_edges(document, &table, selection, edges) {
            let drawn = look.border_at(edge.place, edge.side);
            if !lines.contains(&drawn) {
                lines.push(drawn);
            }
        }
    }
    lines
}

pub fn edges_drawn_with(
    document: &Document,
    selection: Selection,
    line: Option<BorderLine>,
    styles: &TableStyles,
) -> BorderEdges {
    let mut present = BorderEdges::NONE;
    let mut different = BorderEdges::NONE;
    if let Some(table) = document.table_around(selection) {
        let look = document.table_look(&table, styles);
        for edge in selected_edges(document, &table, selection, BorderEdges::ALL) {
            let drawn = look.border_at(edge.place, edge.side);
            present |= edge.kind;
            if line.map_or(!drawn.is_drawn(), |line| drawn != line) {
                different |= edge.kind;
            }
        }
    }
    present.without(different)
}

fn clear_borders(builder: &mut Builder, table: &Table) {
    for cell in table.cells() {
        for side in CellSide::ALL {
            builder.set_attribute(cell.id, side.border_attribute(), None);
        }
    }
}

pub fn apply_border_preset(
    document: &Document,
    selection: Selection,
    preset: Option<BorderPreset>,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    if document.selected_cells(selection).len() > 1 {
        let drawn = BorderEdges::drawn_by(preset);
        let hidden = BorderEdges::ALL.without(drawn);
        for (edges, line) in [(hidden, BorderLine::NONE), (drawn, BorderLine::HAIRLINE)] {
            for edge in selected_edges(document, &table, selection, edges) {
                edge.write(&mut builder, &table, Some(line));
            }
        }
        return builder.finish_keeping_selection();
    }
    let is_styled = document
        .node(table.id())
        .is_some_and(|node| !node.table_style_key().is_empty());
    let stored = preset.or(is_styled.then_some(BorderPreset::All));
    let stored = stored.map(|preset| preset.name().into());
    builder.set_attribute(table.id(), attribute::TABLE_BORDERS, stored);
    clear_borders(&mut builder, &table);
    builder.finish_keeping_selection()
}

pub fn set_cell_shading(
    document: &Document,
    selection: Selection,
    color: Option<ColorChoice>,
    styles: &TableStyles,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(table) = document.table_around(selection) {
        let look = document.table_look(&table, styles);
        for cell in table.cells_in(document.selected_area(&table, selection)) {
            let hides_the_style = || look.styled_shading(cell.place).map(|_| Shading::None);
            let shading = color.map(Shading::Color).or_else(hides_the_style);
            let stored = shading.map(|shading| shading.text().into());
            builder.set_attribute(cell.id, attribute::SHADING, stored);
        }
    }
    builder.finish_keeping_selection()
}

fn stored_parts(parts: ShownParts) -> Option<Value> {
    let text = parts.text();
    (!text.is_empty()).then(|| text.into())
}

pub fn apply_table_style(
    document: &Document,
    selection: Selection,
    key: &str,
    styles: &TableStyles,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let node = table.as_ref().and_then(|table| document.node(table.id()));
    let (Some(table), Some(node)) = (&table, node) else {
        return builder.finish_keeping_selection();
    };
    let style = styles.style(key);
    let mut parts = node.shown_parts();
    parts.striped_rows = style.striped;
    let key = (!key.is_empty()).then(|| key.into());
    builder.set_attribute(table.id(), attribute::TABLE_STYLE, key);
    builder.set_attribute(table.id(), attribute::SHOWN_PARTS, stored_parts(parts));
    builder.set_attribute(table.id(), attribute::TABLE_BORDERS, None);
    clear_borders(&mut builder, table);
    for cell in table.cells() {
        builder.set_attribute(cell.id, attribute::SHADING, None);
    }
    let lacks_header = table.header_row_count() == 0 && table.row_count() > 1;
    if let Some(first) = table.row_id(0).filter(|_| style.header && lacks_header) {
        builder.set_attribute(first, attribute::HEADER, Some(IS_SET.into()));
    }
    builder.finish_keeping_selection()
}

pub fn show_table_part(
    document: &Document,
    selection: Selection,
    part: TablePart,
    is_shown: bool,
) -> Transaction {
    let table = document.table_around(selection);
    let node = table.and_then(|table| document.node(table.id()));
    let mut parts = node.map(|node| node.shown_parts()).unwrap_or_default();
    parts.show(part, is_shown);
    set_table_attribute(
        document,
        selection,
        attribute::SHOWN_PARTS,
        stored_parts(parts),
    )
}

pub fn has_header_row(document: &Document, selection: Selection) -> bool {
    let table = document.table_around(selection);
    table.is_some_and(|table| table.header_row_count() > 0)
}

pub fn toggle_header_rows(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(table) = document.table_around(selection) {
        let area = document.selected_area(&table, selection);
        let wanted = match (table.header_row_count(), area.top) {
            (0, 0) => area.bottom + 1,
            (0, _) => 1,
            _ => 0,
        };
        for row in 0..table.row_count() {
            if let Some(id) = table.row_id(row) {
                let is_header = (row < wanted).then(|| IS_SET.into());
                builder.set_attribute(id, attribute::HEADER, is_header);
            }
        }
    }
    builder.finish_keeping_selection()
}
