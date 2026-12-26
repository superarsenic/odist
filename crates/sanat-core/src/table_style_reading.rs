use crate::style::{BorderLine, PartLook, Shading, TablePart, TableStyle};
use crate::{CellPlace, CellSide, Look, TableLook};

struct StyleReader<'a> {
    look: &'a TableLook<'a>,
    header: usize,
    body_end: usize,
    row: usize,
    column: usize,
    is_striped: bool,
    hides_plain_rows: bool,
}

impl TableLook<'_> {
    pub fn to_style(&self) -> TableStyle {
        let shown = self.shown_parts();
        let (rows, columns) = (self.table().row_count(), self.table().column_count());
        let header = self.header_row_count();
        let has_total = shown.total_row && rows > header;
        let body_end = if has_total { rows - 1 } else { rows };
        let left = usize::from(shown.first_column && columns > 1);
        let right = columns - usize::from(shown.last_column && columns > 2);
        let mut reader = StyleReader {
            look: self,
            header,
            body_end,
            row: header.min(rows.saturating_sub(1)),
            column: left + right.saturating_sub(left + 1) / 2,
            is_striped: shown.striped_rows,
            hides_plain_rows: shown.striped_rows && body_end < header + 2,
        };
        reader.is_striped |= reader.looks_striped();
        if reader.is_striped && !reader.hides_plain_rows {
            reader.row = (header + 1).min(rows.saturating_sub(1));
        }
        reader.read()
    }
}

impl StyleReader<'_> {
    fn read(&self) -> TableStyle {
        let shown = self.look.shown_parts();
        let last_row = self.last_row();
        let last_column = self.last_column();
        let has_body = self.header < self.body_end;
        let mut style = self.look.style().clone();
        style.header = self.header > 0;
        style.striped = self.is_striped;
        if has_body {
            let mut whole = self.whole();
            if self.hides_plain_rows {
                whole.shading = style.own(TablePart::Whole).shading;
            }
            *style.own_mut(TablePart::Whole) = whole;
        }
        if self.header > 0 {
            *style.own_mut(TablePart::HeaderRow) = self.across_rows(0, self.header - 1);
        }
        if self.body_end <= last_row {
            *style.own_mut(TablePart::TotalRow) = self.across_rows(last_row, last_row);
        }
        if self.is_striped && has_body {
            *style.own_mut(TablePart::StripedRows) = PartLook {
                shading: Some(self.shading_at(self.header, self.column)),
                ..PartLook::default()
            };
        }
        if shown.first_column && last_column > 0 {
            let mut look = self.along_column(0);
            look.lines.right = Some(self.line_at(self.row, 0, CellSide::Right));
            *style.own_mut(TablePart::FirstColumn) = look;
        }
        if shown.last_column && last_column > 0 {
            let mut look = self.along_column(last_column);
            look.lines.left = Some(self.line_at(self.row, last_column, CellSide::Left));
            *style.own_mut(TablePart::LastColumn) = look;
        }
        style
    }

    fn last_row(&self) -> usize {
        self.look.table().row_count().saturating_sub(1)
    }

    fn last_column(&self) -> usize {
        self.look.table().column_count().saturating_sub(1)
    }

    fn shading_at(&self, row: usize, column: usize) -> Shading {
        let cell = self.look.table().nearest_cell(CellPlace { row, column });
        cell.and_then(|cell| self.look.shading_of(cell))
            .map_or(Shading::None, Shading::Color)
    }

    fn line_at(&self, row: usize, column: usize, side: CellSide) -> BorderLine {
        self.look.border_at(CellPlace { row, column }, side)
    }

    fn looks_striped(&self) -> bool {
        let at = |offset| self.shading_at(self.header + offset, self.column);
        self.body_end >= self.header + 3 && at(0) != at(1) && at(0) == at(2)
    }

    fn text_look(&self, row: usize, column: usize) -> PartLook {
        let place = CellPlace { row, column };
        let cell = self.look.table().nearest_cell(place);
        let own = cell.map(|cell| self.look.look_of_all_text(cell.id));
        let emphasis = self.look.emphasis_at(place) | own.unwrap_or_default();
        PartLook {
            shading: Some(self.shading_at(row, column)),
            bold: emphasis.contains(Look::BOLD),
            italic: emphasis.contains(Look::ITALIC),
            ..PartLook::default()
        }
    }

    fn read_sides(&self, look: &mut PartLook, row: usize) {
        let last = self.last_column();
        look.lines.left = Some(self.line_at(row, 0, CellSide::Left));
        look.lines.right = Some(self.line_at(row, last, CellSide::Right));
        look.lines.inside_vertical = if self.column < last {
            Some(self.line_at(row, self.column, CellSide::Right))
        } else {
            (self.column > 0).then(|| self.line_at(row, self.column, CellSide::Left))
        };
    }

    fn whole(&self) -> PartLook {
        let mut look = self.text_look(self.row, self.column);
        look.lines.top = Some(self.line_at(0, self.column, CellSide::Top));
        look.lines.bottom = Some(self.line_at(self.last_row(), self.column, CellSide::Bottom));
        look.lines.inside_horizontal = if self.header + 1 < self.body_end {
            Some(self.line_at(self.header, self.column, CellSide::Bottom))
        } else {
            let styled = self.look.style().own(TablePart::Whole);
            styled.lines.inside_horizontal
        };
        self.read_sides(&mut look, self.row);
        look
    }

    fn across_rows(&self, first: usize, last: usize) -> PartLook {
        let mut look = self.text_look(first, self.column);
        look.lines.top = Some(self.line_at(first, self.column, CellSide::Top));
        look.lines.bottom = Some(self.line_at(last, self.column, CellSide::Bottom));
        if first < last {
            let inside = self.line_at(first, self.column, CellSide::Bottom);
            look.lines.inside_horizontal = Some(inside);
        }
        self.read_sides(&mut look, first);
        look
    }

    fn along_column(&self, column: usize) -> PartLook {
        let mut look = self.text_look(self.row, column);
        if look.shading == Some(self.shading_at(self.row, self.column)) {
            look.shading = None;
        }
        look
    }
}
