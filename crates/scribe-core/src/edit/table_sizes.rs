use super::builder::Builder;
use super::table_look::IS_SET;
use crate::table::shares_text;
use crate::{
    CellArea, Document, Id, MAX_ROW_HEIGHT, NARROWEST_SHARE, Selection, Table, TableAlignment,
    Transaction, attribute,
};

const SHARE_TOLERANCE: f64 = 0.00005;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TablePosition {
    pub width: f64,
    pub alignment: TableAlignment,
    pub indent: f64,
}

impl Default for TablePosition {
    fn default() -> Self {
        Self {
            width: 1.0,
            alignment: TableAlignment::Start,
            indent: 0.0,
        }
    }
}

fn within(value: f64, least: f64, most: f64) -> f64 {
    value.max(least).min(most)
}

pub fn set_column_shares(
    document: &Document,
    selection: Selection,
    table: Id,
    shares: &[f64],
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let widths = Some(shares_text(shares).into());
    builder.set_attribute(table, attribute::COLUMN_WIDTHS, widths);
    builder.finish_keeping_selection()
}

pub fn set_table_position(
    document: &Document,
    selection: Selection,
    position: TablePosition,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let narrowest = NARROWEST_SHARE * table.column_count() as f64;
    let indent = match position.alignment {
        TableAlignment::Start => within(position.indent, 0.0, (1.0 - narrowest).max(0.0)),
        TableAlignment::Center | TableAlignment::End => 0.0,
    };
    let room = 1.0 - indent;
    let width = within(position.width, narrowest.min(room), room);
    let mut shares = document.column_shares(&table);
    let before = shares.iter().sum::<f64>();
    if (width - before).abs() > SHARE_TOLERANCE {
        for share in &mut shares {
            *share *= width / before;
        }
        let widths = Some(shares_text(&shares).into());
        builder.set_attribute(table.id(), attribute::COLUMN_WIDTHS, widths);
    }
    let alignment = position.alignment.name().map(Into::into);
    builder.set_attribute(table.id(), attribute::TABLE_ALIGNMENT, alignment);
    let indent = (indent > SHARE_TOLERANCE).then(|| shares_text(&[indent]).into());
    builder.set_attribute(table.id(), attribute::TABLE_INDENT, indent);
    builder.finish_keeping_selection()
}

pub fn set_column_width(document: &Document, selection: Selection, share: f64) -> Transaction {
    let Some(table) = document.table_around(selection) else {
        return Builder::new(document, selection).finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    let is_chosen = |column: usize| (area.left..=area.right).contains(&column);
    let chosen = (area.right - area.left + 1) as f64;
    let node = document.node(table.id());
    let node = node.filter(|node| node.table_alignment() == TableAlignment::Start);
    let available = 1.0 - node.map(|node| node.table_indent()).unwrap_or_default();
    let floor = NARROWEST_SHARE * (table.column_count() as f64 - chosen);
    let most = (available - floor) / chosen;
    let wanted = within(share, NARROWEST_SHARE.min(most), most);
    let mut shares = document.column_shares(&table);
    let others = shares.iter().enumerate();
    let others = others.filter(|(column, _)| !is_chosen(*column));
    let rest = others.map(|(_, share)| share).sum::<f64>();
    let room = available - wanted * chosen;
    let squeeze = (rest > room && rest > floor).then(|| (room - floor) / (rest - floor));
    for (column, share) in shares.iter_mut().enumerate() {
        if is_chosen(column) {
            *share = wanted;
        } else if let Some(squeeze) = squeeze {
            let kept = NARROWEST_SHARE + (*share - NARROWEST_SHARE) * squeeze;
            *share = kept.max(NARROWEST_SHARE);
        }
    }
    set_column_shares(document, selection, table.id(), &shares)
}

pub fn distribute_columns(document: &Document, selection: Selection) -> Transaction {
    let Some(table) = document.table_around(selection) else {
        return Builder::new(document, selection).finish_keeping_selection();
    };
    let mut shares = document.column_shares(&table);
    let chosen = if document.selected_cells(selection).is_empty() {
        Some(shares.as_mut_slice())
    } else {
        let area = document.selected_area(&table, selection);
        shares.get_mut(area.left..=area.right)
    };
    if let Some(chosen) = chosen {
        let average = chosen.iter().sum::<f64>() / chosen.len().max(1) as f64;
        chosen.fill(average);
    }
    set_column_shares(document, selection, table.id(), &shares)
}

pub fn reset_table_sizes(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if let Some(table) = document.table_around(selection) {
        builder.set_attribute(table.id(), attribute::COLUMN_WIDTHS, None);
        for row in rows_in(&table, 0, table.row_count()) {
            builder.set_attribute(row, attribute::ROW_HEIGHT, None);
        }
    }
    builder.finish_keeping_selection()
}

fn rows_in(table: &Table, first: usize, end: usize) -> impl Iterator<Item = Id> {
    (first..end).filter_map(|row| table.row_id(row))
}

fn rows_touched(document: &Document, selection: Selection) -> Vec<Id> {
    let Some(table) = document.table_around(selection) else {
        return Vec::new();
    };
    let CellArea { top, bottom, .. } = document.selected_area(&table, selection);
    rows_in(&table, top, bottom + 1).collect()
}

pub fn selected_rows(document: &Document, selection: Selection) -> Vec<Id> {
    if !document.selected_cells(selection).is_empty() {
        return rows_touched(document, selection);
    }
    let table = document.table_around(selection);
    table.map_or_else(Vec::new, |table| {
        rows_in(&table, 0, table.row_count()).collect()
    })
}

pub fn set_row_heights(
    document: &Document,
    selection: Selection,
    rows: &[Id],
    points: f64,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let height = (points > 0.0).then(|| format!("{:.1}", points.min(MAX_ROW_HEIGHT)));
    for row in rows {
        let height = height.clone().map(Into::into);
        builder.set_attribute(*row, attribute::ROW_HEIGHT, height);
    }
    builder.finish_keeping_selection()
}

pub fn set_selected_row_heights(
    document: &Document,
    selection: Selection,
    points: f64,
) -> Transaction {
    let rows = rows_touched(document, selection);
    set_row_heights(document, selection, &rows, points)
}

pub fn rows_break_across_pages(document: &Document, selection: Selection) -> bool {
    let rows = rows_touched(document, selection);
    let mut nodes = rows.iter().map(|row| document.node(*row));
    !rows.is_empty() && nodes.all(|row| row.is_some_and(|row| row.breaks_across_pages()))
}

pub fn toggle_row_breaks(document: &Document, selection: Selection) -> Transaction {
    let breaks = !rows_break_across_pages(document, selection);
    let mut builder = Builder::new(document, selection);
    for row in rows_touched(document, selection) {
        builder.set_attribute(row, attribute::ROW_BREAKS, breaks.then(|| IS_SET.into()));
    }
    builder.finish_keeping_selection()
}
