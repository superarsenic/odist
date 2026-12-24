use super::builder::{Builder, empty_paragraph};
use super::copying::Copying;
use super::fragment::{copy_table_part, paste_fragment, paste_notes};
use super::table_rows::{Side, caret_place, finish_at_place};
use crate::{
    CellArea, CellPlace, Document, Id, Selection, Table, TableExtent, Transaction, UndoGrouping,
    attribute,
};

const MAX_REPEATED_NODES: usize = 1_000_000;
const MAX_REPEATED_CHARACTERS: usize = 10_000_000;

pub(super) fn paste_cells(
    document: &Document,
    selection: Selection,
    fragment: &Document,
    source: &Table,
) -> Transaction {
    let builder = Builder::new(document, selection).bringing_cells(source.cells().len());
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let mut pasting = Pasting::new(builder, table.id(), fragment, source);
    let selected = document.selected_area(&table, selection);
    let area = if source.row_count() == 1 && source.column_count() == 1 {
        let mut cells = table.cells_in(selected);
        let is_repeated = may_repeat(fragment, cells.len());
        cells.truncate(if is_repeated { cells.len() } else { 1 });
        for cell in &cells {
            pasting.fill(cell.id, source.cells().first().map(|cell| cell.id));
        }
        let first = cells.first().map(|cell| cell.place);
        match first.filter(|_| !is_repeated) {
            Some(first) => CellArea::spanning(first, first),
            None => selected,
        }
    } else {
        let area = repeated_to_fill(selected, source, fragment);
        pasting.paste_over(area);
        area
    };
    let builder = pasting.finish();
    let end = CellPlace {
        row: area.bottom,
        column: area.right,
    };
    let table = builder.document().table(table.id());
    let caret = table.and_then(|table| {
        let last = table.nearest_cell(end)?;
        builder.document().end_of_cell(last.id)
    });
    let caret = caret.unwrap_or(selection.caret);
    builder.finish(UndoGrouping::Separate, caret)
}

pub fn insert_table_part(
    document: &Document,
    selection: Selection,
    part: &Document,
    extent: TableExtent,
    side: Side,
) -> Transaction {
    let source = part.body_roots().iter().find_map(|id| part.table(*id));
    let (Some(table), Some(source), TableExtent::Row | TableExtent::Column) =
        (document.table_around(selection), source, extent)
    else {
        return paste_fragment(document, selection, part);
    };
    let mut builder = Builder::new(document, selection).bringing_cells(source.cells().len());
    let selected = document.selected_area(&table, selection);
    let mut landing = caret_place(document, &table, selection);
    let mut start = CellPlace::default();
    if extent == TableExtent::Row {
        let beside = side.beside(selected.top, selected.bottom);
        let count = source.row_count();
        let rows = builder.insert_rows(&table, beside.boundary, beside.neighbour, count);
        for (row, id) in rows.into_iter().enumerate() {
            let original = source.row_id(row).and_then(|row| part.node(row));
            for name in [attribute::ROW_HEIGHT, attribute::ROW_BREAKS] {
                let value = original.and_then(|row| row.attributes.get(name));
                builder.set_attribute(id, name, value.cloned());
            }
        }
        start.row = beside.boundary;
        landing.row = beside.boundary;
    } else {
        let beside = side.beside(selected.left, selected.right);
        let count = source.column_count();
        builder.insert_columns(&table, beside.boundary, beside.neighbour, count);
        start.column = beside.boundary;
        landing.column = beside.boundary;
    }
    let mut pasting = Pasting::new(builder, table.id(), part, &source);
    pasting.paste_over(CellArea {
        top: start.row,
        left: start.column,
        bottom: start.row + source.row_count() - 1,
        right: start.column + source.column_count() - 1,
    });
    finish_at_place(pasting.finish(), selection, table.id(), landing)
}

pub fn duplicate_table_part(
    document: &Document,
    selection: Selection,
    extent: TableExtent,
) -> Transaction {
    let part = copy_table_part(document, selection, extent);
    insert_table_part(document, selection, &part, extent, Side::After)
}

fn may_repeat(fragment: &Document, times: usize) -> bool {
    let characters = fragment.blocks().map(|node| node.text_length() as usize);
    let fits = |size: usize, most: usize| size.checked_mul(times).is_some_and(|all| all <= most);
    times == 1
        || (fits(fragment.node_count(), MAX_REPEATED_NODES)
            && fits(characters.sum(), MAX_REPEATED_CHARACTERS))
}

fn repeated_to_fill(selected: CellArea, source: &Table, fragment: &Document) -> CellArea {
    let (rows, columns) = (source.row_count(), source.column_count());
    let height = selected.bottom - selected.top + 1;
    let width = selected.right - selected.left + 1;
    let has_room = height >= rows
        && width >= columns
        && may_repeat(fragment, (height / rows) * (width / columns));
    let filled = |available: usize, size: usize| {
        if has_room && available.is_multiple_of(size) {
            available
        } else {
            size
        }
    };
    CellArea {
        bottom: selected.top + filled(height, rows) - 1,
        right: selected.left + filled(width, columns) - 1,
        ..selected
    }
}

struct Pasting<'a> {
    builder: Builder,
    table: Id,
    copying: Copying<'a>,
    fragment: &'a Document,
    source: &'a Table,
}

impl<'a> Pasting<'a> {
    fn new(builder: Builder, table: Id, fragment: &'a Document, source: &'a Table) -> Self {
        Self {
            builder,
            table,
            copying: Copying::from(fragment),
            fragment,
            source,
        }
    }

    fn paste_over(&mut self, area: CellArea) {
        let (rows, columns) = area.size();
        if !self.builder.may_fill(self.source, rows, columns) {
            return;
        }
        self.grow(area);
        if let Some(table) = self.builder.document().table(self.table) {
            self.builder.split_merged(&table, area);
        }
        let Some(table) = self.builder.document().table(self.table) else {
            return;
        };
        for row in area.top..=area.bottom {
            for column in area.left..=area.right {
                let place = CellPlace { row, column };
                let target = table.owner(place).filter(|cell| cell.place == place);
                if let Some(target) = target {
                    let place = CellPlace {
                        row: (row - area.top) % self.source.row_count(),
                        column: (column - area.left) % self.source.column_count(),
                    };
                    self.paste_one(target.id, place);
                }
            }
        }
        self.builder.drop_empty_rows(self.table);
    }

    fn paste_one(&mut self, target: Id, place: CellPlace) {
        match self.source.owner(place) {
            Some(cell) if cell.place == place => {
                self.fill(target, Some(cell.id));
                self.builder
                    .set_span(target, attribute::ROW_SPAN, cell.row_span);
                self.builder
                    .set_span(target, attribute::COLUMN_SPAN, cell.column_span);
            }
            Some(_) => self.builder.remove_tree(target),
            None => self.fill(target, None),
        }
    }

    fn grow(&mut self, area: CellArea) {
        if let Some(table) = self.builder.document().table(self.table) {
            let rows = table.row_count();
            if area.bottom >= rows {
                let missing = area.bottom + 1 - rows;
                self.builder.insert_rows(&table, rows, rows - 1, missing);
            }
        }
        if let Some(table) = self.builder.document().table(self.table) {
            let columns = table.column_count();
            if area.right >= columns {
                let missing = area.right + 1 - columns;
                self.builder
                    .insert_columns(&table, columns, columns - 1, missing);
            }
        }
    }

    fn fill(&mut self, target: Id, source: Option<Id>) {
        self.builder.remove_children(Some(target));
        self.builder.set_attribute(target, attribute::FORMULA, None);
        let Some(source) = source.and_then(|id| self.fragment.node(id)) else {
            let paragraph = empty_paragraph(Some(target));
            self.builder.insert_nodes(None, vec![paragraph]);
            return;
        };
        for (name, value) in source.attributes.iter() {
            if name != attribute::ROW_SPAN && name != attribute::COLUMN_SPAN {
                self.builder
                    .set_attribute(target, name, Some(value.clone()));
            }
        }
        let document = self.builder.document();
        self.copying
            .copy_fitting(document, source.children(), Some(target), None);
        self.builder
            .push_all(std::mem::take(&mut self.copying.operations));
    }

    fn finish(mut self) -> Builder {
        paste_notes(&mut self.builder, self.copying, self.fragment);
        self.builder
    }
}
