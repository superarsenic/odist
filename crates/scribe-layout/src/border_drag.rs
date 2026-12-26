use crate::document_layout::DocumentLayout;
use crate::tables::TableBorder;
use crate::units::points;
use scribe_core::{Id, TableAlignment};
use scribe_scene::Point;

const NARROWEST_COLUMN: f64 = 28.0;

#[derive(Clone, Debug, PartialEq)]
pub struct GrabbedBorder {
    pressed: (f64, f64),
    before: Before,
}

#[derive(Clone, Debug, PartialEq)]
enum Before {
    Columns {
        table: Id,
        column: usize,
        shares: Vec<f64>,
        table_width: f64,
        indent: f64,
        is_centered: bool,
    },
    Row {
        row: Id,
        height: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum PulledSize {
    Columns { table: Id, shares: Vec<f64> },
    Row { row: Id, points: f64 },
}

impl DocumentLayout {
    pub fn grab_border(&self, border: TableBorder, point: Point) -> Option<GrabbedBorder> {
        let before = match border {
            TableBorder::AfterColumn { table, column } => {
                let node = self.document.node(table)?;
                let alignment = node.table_alignment();
                Before::Columns {
                    table,
                    column,
                    shares: self.document.column_shares(&*self.document.table(table)?),
                    table_width: self.blocks.area_of(table)?.room.width.into(),
                    indent: match alignment {
                        TableAlignment::Start => node.table_indent(),
                        TableAlignment::Center | TableAlignment::End => 0.0,
                    },
                    is_centered: alignment == TableAlignment::Center,
                }
            }
            TableBorder::BelowRow { table, row } => Before::Row {
                row: self.document.table(table)?.row_id(row)?,
                height: self.blocks.grid(table)?.height_of(row..row + 1),
            },
        };
        Some(GrabbedBorder {
            pressed: self.in_document(point),
            before,
        })
    }

    pub fn pull_border(&self, grabbed: &GrabbedBorder, point: Point) -> PulledSize {
        let (x, y) = self.in_document(point);
        let (from_x, from_y) = grabbed.pressed;
        match &grabbed.before {
            Before::Columns {
                table,
                column,
                shares,
                table_width,
                indent,
                is_centered,
            } => {
                let is_outer = column + 1 == shares.len();
                let pull = if is_outer && *is_centered { 2.0 } else { 1.0 };
                let change = pull * (x - from_x) / table_width;
                PulledSize::Columns {
                    table: *table,
                    shares: with_wider_column(
                        shares,
                        *column,
                        change,
                        (NARROWEST_COLUMN / table_width, 1.0 - indent),
                    ),
                }
            }
            Before::Row { row, height } => PulledSize::Row {
                row: *row,
                points: points((height + y - from_y).max(0.0)),
            },
        }
    }

    fn in_document(&self, point: Point) -> (f64, f64) {
        (point.x.into(), self.top + f64::from(point.y))
    }
}

fn with_wider_column(
    before: &[f64],
    column: usize,
    change: f64,
    (narrowest, available): (f64, f64),
) -> Vec<f64> {
    let narrowest = before.iter().copied().fold(narrowest, f64::min);
    let mut shares = before.to_vec();
    let next = before.get(column + 1).copied();
    let most = next.map_or_else(
        || (available - before.iter().sum::<f64>()).max(0.0),
        |next| next - narrowest,
    );
    if let Some(share) = shares.get_mut(column) {
        let change = change.min(most).max(narrowest - *share);
        *share += change;
        if let Some(next) = shares.get_mut(column + 1) {
            *next -= change;
        }
    }
    shares
}
