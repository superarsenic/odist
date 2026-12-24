use crate::id_map::IdMap;
use crate::{Document, Id, Node, NodeKind, Position, Selection, attribute};
use serde_json::Value;
use std::ops::Range;
use std::sync::{Arc, PoisonError, RwLock};

pub const MAX_TABLE_SPAN: usize = 1000;

const SHARE_UNITS: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellPlace {
    pub row: usize,
    pub column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableCell {
    pub id: Id,
    pub place: CellPlace,
    pub row_span: usize,
    pub column_span: usize,
}

impl TableCell {
    pub fn end_row(&self) -> usize {
        self.place.row + self.row_span
    }

    pub fn end_column(&self) -> usize {
        self.place.column + self.column_span
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellArea {
    pub top: usize,
    pub left: usize,
    pub bottom: usize,
    pub right: usize,
}

impl CellArea {
    fn around(self, cell: &TableCell) -> Self {
        Self {
            top: self.top.min(cell.place.row),
            left: self.left.min(cell.place.column),
            bottom: self.bottom.max(cell.end_row() - 1),
            right: self.right.max(cell.end_column() - 1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TableExtent {
    Cell,
    Row,
    Column,
    Table,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TableRow {
    id: Id,
    cells: Range<usize>,
}

#[derive(Clone, Debug)]
pub struct Table {
    id: Id,
    rows: Vec<TableRow>,
    cells: Vec<TableCell>,
    grid: Vec<Vec<Option<usize>>>,
    indexes: IdMap<usize>,
    column_count: usize,
}

impl Table {
    fn of(document: &Document, table: &Node) -> Self {
        let row_count = table.children().len();
        let mut read = Self {
            id: table.id,
            rows: Vec::with_capacity(row_count),
            cells: Vec::new(),
            grid: vec![Vec::new(); row_count],
            indexes: IdMap::default(),
            column_count: 0,
        };
        for (row, id) in table.children().iter().enumerate() {
            let first = read.cells.len();
            let mut column = 0;
            for cell in document.siblings(Some(*id)) {
                if let Some(cell) = document.node(*cell) {
                    column = read.add_cell(cell, row, column);
                }
            }
            read.rows.push(TableRow {
                id: *id,
                cells: first..read.cells.len(),
            });
        }
        read
    }

    fn add_cell(&mut self, cell: &Node, row: usize, mut column: usize) -> usize {
        while !self.is_free(row, column) {
            column += 1;
        }
        let wanted = cell.stored_span(attribute::COLUMN_SPAN);
        let is_wider = |width: &usize| {
            *width < wanted && column + width < MAX_TABLE_SPAN && self.is_free(row, column + width)
        };
        let column_span = 1 + (1..wanted).take_while(is_wider).count();
        let rows_below = self.grid.len() - row;
        let read = TableCell {
            id: cell.id,
            place: CellPlace { row, column },
            row_span: cell.stored_span(attribute::ROW_SPAN).min(rows_below),
            column_span,
        };
        let index = self.cells.len();
        for slots in self.grid.iter_mut().skip(row).take(read.row_span) {
            if slots.len() < read.end_column() {
                slots.resize(read.end_column(), None);
            }
            for slot in slots.iter_mut().skip(column).take(column_span) {
                *slot = Some(index);
            }
        }
        self.indexes.insert(read.id, index);
        self.cells.push(read);
        self.column_count = self.column_count.max(read.end_column());
        read.end_column()
    }

    fn is_free(&self, row: usize, column: usize) -> bool {
        self.index_at(CellPlace { row, column }).is_none()
    }

    fn index_at(&self, place: CellPlace) -> Option<usize> {
        *self.grid.get(place.row)?.get(place.column)?
    }

    pub fn id(&self) -> Id {
        self.id
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn column_count(&self) -> usize {
        self.column_count
    }

    pub fn row_id(&self, row: usize) -> Option<Id> {
        self.rows.get(row).map(|row| row.id)
    }

    pub fn cells(&self) -> &[TableCell] {
        &self.cells
    }

    pub fn cells_of_row(&self, row: usize) -> &[TableCell] {
        self.rows
            .get(row)
            .and_then(|row| self.cells.get(row.cells.clone()))
            .unwrap_or_default()
    }

    pub fn cell(&self, id: Id) -> Option<&TableCell> {
        self.cells.get(*self.indexes.get(&id)?)
    }

    pub fn next_cell(&self, id: Id) -> Option<&TableCell> {
        self.cells.get(self.indexes.get(&id)? + 1)
    }

    pub fn previous_cell(&self, id: Id) -> Option<&TableCell> {
        self.cells.get(self.indexes.get(&id)?.checked_sub(1)?)
    }

    pub fn owner(&self, place: CellPlace) -> Option<&TableCell> {
        self.cells.get(self.index_at(place)?)
    }

    pub fn nearest_cell(&self, place: CellPlace) -> Option<&TableCell> {
        let row = place.row.min(self.row_count().checked_sub(1)?);
        (0..=place.column.min(self.column_count.saturating_sub(1)))
            .rev()
            .find_map(|column| self.owner(CellPlace { row, column }))
            .or_else(|| self.cells_of_row(row).first())
    }

    pub fn area_between(&self, one: CellPlace, other: CellPlace) -> CellArea {
        let mut area = CellArea {
            top: one.row.min(other.row),
            left: one.column.min(other.column),
            bottom: one.row.max(other.row),
            right: one.column.max(other.column),
        };
        loop {
            let cells = self.cells_in(area);
            let wider = cells.iter().fold(area, CellArea::around);
            if wider == area {
                return area;
            }
            area = wider;
        }
    }

    pub fn cells_in(&self, area: CellArea) -> Vec<TableCell> {
        let rows = self.grid.iter().take(area.bottom + 1).skip(area.top);
        let mut found: Vec<usize> = rows
            .flat_map(|slots| slots.iter().take(area.right + 1).skip(area.left))
            .copied()
            .flatten()
            .collect();
        found.sort_unstable();
        found.dedup();
        found
            .into_iter()
            .filter_map(|index| self.cells.get(index).copied())
            .collect()
    }
}

impl Document {
    pub fn column_shares(&self, table: &Table) -> Vec<f64> {
        let columns = table.column_count();
        let stored = self
            .node(table.id())
            .and_then(|node| node.attributes.get(attribute::COLUMN_WIDTHS))
            .and_then(Value::as_str)
            .and_then(|text| shares_from(text, columns));
        stored.unwrap_or_else(|| vec![1.0 / columns.max(1) as f64; columns])
    }

    pub fn header_row_count(&self, table: &Table) -> usize {
        let is_header = |row: &&TableRow| {
            self.node(row.id)
                .is_some_and(|node| node.attributes.get(attribute::HEADER).is_some())
        };
        table.rows.iter().take_while(is_header).count()
    }

    pub(crate) fn shares_of(&self, table: &Table, area: CellArea) -> Option<String> {
        let shares = self.column_shares(table);
        self.stretched_shares(table, shares.get(area.left..=area.right)?)
    }

    pub(crate) fn stretched_shares(&self, table: &Table, wanted: &[f64]) -> Option<String> {
        self.node(table.id())?
            .attributes
            .get(attribute::COLUMN_WIDTHS)?;
        let width = self.column_shares(table).iter().sum::<f64>();
        let scale = width / wanted.iter().sum::<f64>();
        let units = wanted
            .iter()
            .map(|share| (share * scale * SHARE_UNITS).round().max(1.0).to_string());
        Some(units.collect::<Vec<String>>().join(","))
    }
}

fn shares_from(text: &str, columns: usize) -> Option<Vec<f64>> {
    let shares: Vec<f64> = text
        .split(',')
        .map(|part| part.parse::<u32>().ok().filter(|units| *units > 0))
        .map(|units| Some(f64::from(units?) / SHARE_UNITS))
        .collect::<Option<_>>()?;
    let total = shares.iter().sum::<f64>().max(1.0);
    (shares.len() == columns).then(|| shares.iter().map(|share| share / total).collect())
}

impl Node {
    fn stored_span(&self, name: &str) -> usize {
        let span = match self.attributes.get(name) {
            Some(Value::Number(number)) => number.as_u64(),
            Some(Value::String(text)) => text.parse().ok(),
            _ => None,
        };
        span.and_then(|span| usize::try_from(span).ok())
            .unwrap_or(1)
            .clamp(1, MAX_TABLE_SPAN)
    }
}

#[derive(Debug, Default)]
pub(crate) struct KnownTables(RwLock<IdMap<Arc<Table>>>);

impl KnownTables {
    fn get(&self, id: Id) -> Option<Arc<Table>> {
        let known = self.0.read().unwrap_or_else(PoisonError::into_inner);
        known.get(&id).cloned()
    }

    fn add(&self, table: Arc<Table>) {
        let mut known = self.0.write().unwrap_or_else(PoisonError::into_inner);
        known.insert(table.id, table);
    }
}

impl Document {
    pub fn table(&self, id: Id) -> Option<Arc<Table>> {
        let node = self.node(id).filter(|node| node.kind == NodeKind::Table)?;
        if let Some(table) = self.tables.get(id) {
            return Some(table);
        }
        let table = Arc::new(Table::of(self, node));
        self.tables.add(Arc::clone(&table));
        Some(table)
    }

    pub fn table_at(&self, id: Id) -> Option<Arc<Table>> {
        let mut around = self.node(id).into_iter().chain(self.ancestors(id));
        let table = around.find(|node| node.kind == NodeKind::Table)?;
        self.table(table.id)
    }

    pub fn cell_holding<'a>(&self, table: &'a Table, id: Id) -> Option<&'a TableCell> {
        table.cell(id).or_else(|| {
            self.ancestors(id)
                .find_map(|ancestor| table.cell(ancestor.id))
        })
    }

    pub fn table_around(&self, selection: Selection) -> Option<Arc<Table>> {
        let anchor = selection.anchor.node;
        let shared = self
            .ancestors(selection.caret.node)
            .find(|node| node.kind == NodeKind::Table && self.is_within(anchor, node.id));
        match shared {
            Some(table) => self.table(table.id),
            None => self.table_at(selection.caret.node),
        }
    }

    pub fn selected_area(&self, table: &Table, selection: Selection) -> CellArea {
        let place_of = |id| self.cell_holding(table, id).map(|cell| cell.place);
        let caret = place_of(selection.caret.node).unwrap_or_default();
        let anchor = place_of(selection.anchor.node).unwrap_or(caret);
        table.area_between(anchor, caret)
    }

    pub fn selected_cells(&self, selection: Selection) -> Vec<TableCell> {
        if selection.anchor.node == selection.caret.node {
            return Vec::new();
        }
        let Some(table) = self.table_around(selection) else {
            return Vec::new();
        };
        let ends = [selection.anchor, selection.caret]
            .map(|position| self.cell_holding(&table, position.node));
        match ends {
            [Some(anchor), Some(caret)] if anchor.id != caret.id => {
                table.cells_in(table.area_between(anchor.place, caret.place))
            }
            _ => Vec::new(),
        }
    }

    pub fn extend_in_table(&self, selection: Selection, extent: TableExtent) -> Selection {
        let Some(table) = self.table_around(selection) else {
            return selection;
        };
        let mut area = self.selected_area(&table, selection);
        if matches!(extent, TableExtent::Row | TableExtent::Table) {
            area.left = 0;
            area.right = table.column_count().saturating_sub(1);
        }
        if matches!(extent, TableExtent::Column | TableExtent::Table) {
            area.top = 0;
            area.bottom = table.row_count().saturating_sub(1);
        }
        let cell_at = |row, column| table.nearest_cell(CellPlace { row, column });
        let start = cell_at(area.top, area.left).and_then(|cell| self.start_of_cell(cell.id));
        let end = cell_at(area.bottom, area.right).and_then(|cell| self.end_of_cell(cell.id));
        match (start, end) {
            (Some(anchor), Some(caret)) => Selection { anchor, caret },
            _ => selection,
        }
    }

    pub fn start_of_cell(&self, cell: Id) -> Option<Position> {
        let mut children = self.siblings(Some(cell)).iter();
        let direct = children.find_map(|id| self.node(*id).filter(|node| !node.is_container()));
        let first = direct.or_else(|| self.first_block_within(cell))?;
        Some(Position::new(first.id, 0))
    }

    pub fn end_of_cell(&self, cell: Id) -> Option<Position> {
        let mut children = self.siblings(Some(cell)).iter().rev();
        let direct = children.find_map(|id| self.node(*id).filter(|node| !node.is_container()));
        let last = direct.or_else(|| self.last_block_within(cell))?;
        Some(Position::new(last.id, last.text_length()))
    }
}
