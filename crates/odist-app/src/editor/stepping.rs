use super::page::{Page, ROOM_AROUND_CARET};
use odist_core::Position;
use odist_layout::Movement;
use odist_vim::ScreenPlace;

const WITHIN_REACH: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Stepping {
    line: Option<(Position, f32)>,
    column: Option<(Position, f64)>,
}

impl Page {
    pub fn lines_away(&mut self, from: Position, lines: i32) -> Position {
        let kept = self.stepping.line.filter(|(place, _)| *place == from);
        let x = match kept {
            Some((_, x)) => Some(x),
            None => self.layout_mut().caret_x(from),
        };
        let reached = (0..lines.unsigned_abs())
            .try_fold(from, |place, _| {
                self.next_line(place, lines > 0, x).ok_or(place)
            })
            .unwrap_or_else(|last| last);
        self.stepping.line = x.map(|x| (reached, x));
        reached
    }

    fn next_line(&mut self, from: Position, down: bool, x: Option<f32>) -> Option<Position> {
        let movement = if down { Movement::Down } else { Movement::Up };
        let line = self.layout_mut().line_of(from);
        let reached = self.layout_mut().moved(from, movement, x);
        (self.layout_mut().line_of(reached) != line).then_some(reached)
    }

    pub fn half_a_view_away(&mut self, from: Position, down: bool, lines: Option<u32>) -> Position {
        let half = self.layout().view_height() / 2.0;
        let start = self.middle_of(from);
        let step = if down { 1 } else { -1 };
        let mut reached = from;
        let mut left = lines.unwrap_or(u32::MAX);
        while left > 0 {
            let next = self.lines_away(reached, step);
            let distance = (self.middle_of(next) - start).abs();
            if next == reached || (lines.is_none() && distance > half && reached != from) {
                break;
            }
            reached = next;
            left -= 1;
        }
        let distance = self.middle_of(reached) - start;
        if distance * f64::from(step) > 0.0 {
            self.layout_mut().scroll_by(distance);
        }
        reached
    }

    pub fn scroll_line_to(&mut self, place: ScreenPlace) {
        let caret = self.selection().caret;
        let Some(line) = self.layout_mut().caret_rectangle(caret) else {
            return;
        };
        let height = self.layout().view_height();
        let above = f64::from(self.room_above_caret());
        let line_height = f64::from(line.height);
        let wanted = match place {
            ScreenPlace::Top => above + WITHIN_REACH,
            ScreenPlace::Middle => f64::midpoint(above, height) - line_height / 2.0,
            ScreenPlace::Bottom => {
                height - f64::from(ROOM_AROUND_CARET) - line_height - WITHIN_REACH
            }
        };
        self.layout_mut().scroll_by(f64::from(line.y) - wanted);
    }

    pub fn columns_away(&mut self, from: Position, columns: i32) -> Position {
        let kept = self.stepping.column.filter(|(place, _)| *place == from);
        let y = kept.map_or_else(|| self.middle_of(from), |(_, y)| y);
        let mut reached = from;
        for _ in 0..columns.unsigned_abs() {
            let Some(next) = self.layout_mut().column_beside(reached, columns > 0, y) else {
                break;
            };
            reached = next;
        }
        self.stepping.column = Some((reached, y));
        reached
    }

    fn middle_of(&mut self, position: Position) -> f64 {
        let top = self.layout().top();
        let caret = self.layout_mut().caret_rectangle(position);
        caret.map_or(top, |caret| top + f64::from(caret.y + caret.height / 2.0))
    }
}
