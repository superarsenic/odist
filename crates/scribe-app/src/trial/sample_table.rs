use crate::borders::{BorderEdit, BorderLine, BorderTarget, Edges, SharedLook};
use gpui::{App, Entity, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Above { row: usize, column: usize },
    Before { row: usize, column: usize },
}

pub struct SampleTable {
    pub rows: usize,
    pub columns: usize,
    pub has_caret: bool,
    pub changes: usize,
    above: Vec<BorderLine>,
    before: Vec<BorderLine>,
}

impl SampleTable {
    pub fn new(rows: usize, columns: usize, line: BorderLine) -> Self {
        Self {
            rows,
            columns,
            has_caret: true,
            changes: 0,
            above: vec![line; (rows + 1) * columns],
            before: vec![line; rows * (columns + 1)],
        }
    }

    pub fn line(&self, place: Place) -> BorderLine {
        match place {
            Place::Above { row, column } => self.above[row * self.columns + column],
            Place::Before { row, column } => self.before[row * (self.columns + 1) + column],
        }
    }

    fn line_mut(&mut self, place: Place) -> &mut BorderLine {
        match place {
            Place::Above { row, column } => &mut self.above[row * self.columns + column],
            Place::Before { row, column } => &mut self.before[row * (self.columns + 1) + column],
        }
    }

    pub fn places(&self) -> Vec<(Place, Edges)> {
        let (rows, columns) = (self.rows, self.columns);
        let above = (0..=rows).flat_map(move |row| {
            let edge = match row {
                0 => Edges::TOP,
                _ if row == rows => Edges::BOTTOM,
                _ => Edges::INSIDE_HORIZONTAL,
            };
            (0..columns).map(move |column| (Place::Above { row, column }, edge))
        });
        let before = (0..=columns).flat_map(move |column| {
            let edge = match column {
                0 => Edges::LEFT,
                _ if column == columns => Edges::RIGHT,
                _ => Edges::INSIDE_VERTICAL,
            };
            (0..rows).map(move |row| (Place::Before { row, column }, edge))
        });
        above.chain(before).collect()
    }

    pub fn lines_at(&self, edges: Edges) -> Vec<BorderLine> {
        self.places()
            .into_iter()
            .filter(|(_, edge)| edges.contains(*edge))
            .map(|(place, _)| self.line(place))
            .collect()
    }

    fn change(&mut self, edit: BorderEdit) {
        self.changes += 1;
        for (place, edge) in self.places() {
            if edit.edges.contains(edge) {
                let line = self.line_mut(place);
                *line = edit.change.apply(*line, edit.pen);
            }
        }
    }
}

pub struct SampleTarget(pub Entity<SampleTable>);

impl BorderTarget for SampleTarget {
    fn look(&self, edges: Edges, cx: &App) -> Option<SharedLook> {
        let table = self.0.read(cx);
        table
            .has_caret
            .then(|| SharedLook::of(table.lines_at(edges)))
    }

    fn change(&self, edit: BorderEdit, _: &mut Window, cx: &mut App) {
        self.0.update(cx, |table, cx| {
            table.change(edit);
            cx.notify();
        });
    }
}
