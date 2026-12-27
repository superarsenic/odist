use crate::document_layout::DocumentLayout;
use crate::units::points;
use crate::written::{Source, natural_width};
use odist_core::{Id, NodeKind, TableAlignment, TableCell};

const NARROWEST_CONTENT: f32 = 8.0;
const CONTENT_SLACK: f32 = 1.0;

impl DocumentLayout {
    pub fn points_across(&self, table: Id) -> Option<f64> {
        let area = self.blocks.area_of(table)?;
        Some(points(area.room.width.into()))
    }

    pub fn tallest_row(&mut self, rows: &[Id]) -> Option<f64> {
        let table = self.blocks.parent_of(*rows.first()?)?;
        self.lay_out_within(table);
        let grid = self.blocks.grid(table)?;
        let heights = rows.iter().filter_map(|row| {
            let row = self.blocks.row_index(*row)?;
            Some(points(grid.height_of(row..row + 1)))
        });
        heights.max_by(f64::total_cmp)
    }

    pub fn shares_fitting_content(&mut self, table: Id) -> Option<Vec<f64>> {
        self.lay_out_within(table);
        let known = self.document.table(table)?;
        let node = self.document.node(table)?;
        let indent = match node.table_alignment() {
            TableAlignment::Start => node.table_indent(),
            TableAlignment::Center | TableAlignment::End => 0.0,
        };
        let whole = f64::from(self.blocks.area_of(table)?.room.width);
        let mut wanted = vec![0.0_f64; known.column_count()];
        let mut spanning = Vec::new();
        for cell in known.cells() {
            let width = f64::from(self.natural_width_of_cell(cell));
            match wanted.get_mut(cell.place.column..cell.end_column()) {
                Some([column]) => *column = column.max(width),
                _ => spanning.push((cell, width)),
            }
        }
        for (cell, width) in spanning {
            if let Some(columns) = wanted.get_mut(cell.place.column..cell.end_column()) {
                let missing = (width - columns.iter().sum::<f64>()).max(0.0);
                let added = missing / columns.len() as f64;
                columns.iter_mut().for_each(|column| *column += added);
            }
        }
        share_out(&mut wanted, (1.0 - indent) * whole);
        Some(wanted.iter().map(|width| width / whole).collect())
    }

    fn lay_out_within(&mut self, table: Id) {
        let document = self.document.clone();
        for block in document.blocks_within(table) {
            self.paragraph(block.id);
        }
    }

    fn natural_width_of_cell(&mut self, cell: &TableCell) -> f32 {
        let content = if self.blocks.is_turned_cell(cell.id) {
            self.blocks.thickness_of_turned(cell.id)
        } else {
            self.natural_width_inside(cell.id)
        };
        let frame = self.blocks.cell_frame(cell.id);
        let padding = frame.map_or(0.0, |frame| frame.padding.left + frame.padding.right);
        content.max(NARROWEST_CONTENT) + padding + CONTENT_SLACK
    }

    fn natural_width_inside(&mut self, container: Id) -> f32 {
        let children = self.document.siblings(Some(container)).to_vec();
        let widths = children.into_iter().map(|child| {
            let Some(node) = self.document.node(child).cloned() else {
                return 0.0;
            };
            match node.kind {
                NodeKind::Table => self.blocks.width_of_table(child),
                _ if node.is_container() => {
                    let framing = self.blocks.framing(child);
                    let side = framing.map_or(0.0, |framing| framing.spacing.side);
                    self.natural_width_inside(child) + 2.0 * side
                }
                _ => {
                    let Some(area) = self.blocks.area_of(child) else {
                        return 0.0;
                    };
                    let source = Source {
                        node: &node,
                        counted: &self.blocks.counted(child),
                        insertion: None,
                        with_other_number: None,
                        entries: &self.settings.entries,
                    };
                    let styles = &self.settings.styles;
                    natural_width(&mut self.typesetter, styles, source, &area.room)
                }
            }
        });
        widths.fold(0.0, f32::max)
    }
}

fn share_out(wanted: &mut [f64], available: f64) {
    let mut narrow_first: Vec<&mut f64> = wanted.iter_mut().collect();
    narrow_first.sort_by(|one, other| one.total_cmp(other));
    let mut room = available;
    let mut left = narrow_first.len();
    for width in narrow_first {
        *width = width.min(room / left as f64);
        room -= *width;
        left -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_columns_keep_their_width_and_wide_ones_share_the_rest() {
        let mut wanted = [500.0, 20.0, 300.0];
        share_out(&mut wanted, 420.0);
        assert_eq!(wanted, [200.0, 20.0, 200.0]);
        let mut wanted = [50.0, 20.0];
        share_out(&mut wanted, 420.0);
        assert_eq!(wanted, [50.0, 20.0]);
    }
}
