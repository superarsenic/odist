use crate::document_layout::DocumentLayout;
use crate::written::WrittenParagraph;
use odist_core::{CellPlace, CharOffset, Id, Position};
use odist_scene::{Point, Rectangle};
use std::sync::Arc;

const JUST_INSIDE: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    PageUp,
    PageDown,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

impl DocumentLayout {
    pub fn caret_x(&mut self, position: Position) -> Option<f32> {
        let written = self.paragraph(position.node)?;
        let caret = self.caret_in_text(position)?.x;
        let area = self.blocks.area_of(position.node)?;
        if written.turned().is_some() {
            return Some(area.left + caret.clamp(0.0, area.room.width - 1.0));
        }
        Some(self.text_left(position.node) + caret)
    }

    pub fn line_of(&mut self, position: Position) -> Option<(Position, Position)> {
        let written = self.paragraph(position.node)?;
        let layout = written.layout();
        let line = layout.line_at(written.shown_offset(position.offset));
        Some((
            at(&written, position.node, layout.line_start(line)),
            at(&written, position.node, layout.line_end(line)),
        ))
    }

    fn is_contents(&mut self, node: Id) -> bool {
        let written = self.paragraph(node);
        written.is_some_and(|written| written.contents().is_some())
    }

    fn out_of_contents(&mut self, from: Position, movement: Movement) -> Option<Position> {
        if !self.is_contents(from.node) {
            return None;
        }
        let forward = match movement {
            Movement::Left | Movement::WordLeft => false,
            Movement::Right | Movement::WordRight => true,
            _ => return None,
        };
        Some(self.edge_of_neighbour(from.node, forward).unwrap_or(from))
    }

    pub fn moved(&mut self, from: Position, movement: Movement, x: Option<f32>) -> Position {
        if let Some(outside) = self.out_of_contents(from, movement) {
            return outside;
        }
        let to = match movement {
            Movement::Left => self.beside(from, false),
            Movement::Right => self.beside(from, true),
            Movement::WordLeft => self.word_beside(from, false),
            Movement::WordRight => self.word_beside(from, true),
            Movement::Up => self.line_beside(from, false, x),
            Movement::Down => self.line_beside(from, true, x),
            Movement::PageUp => self.page_beside(from, false, x),
            Movement::PageDown => self.page_beside(from, true, x),
            Movement::LineStart => self.line_of(from).map(|(start, _)| start),
            Movement::LineEnd => self.line_of(from).map(|(_, end)| end),
            Movement::DocumentStart => self
                .document
                .first_block()
                .map(|node| Position::new(node.id, 0)),
            Movement::DocumentEnd => self
                .document
                .last_block()
                .map(|node| Position::new(node.id, node.text_length())),
        };
        to.unwrap_or(from)
    }

    pub fn column_beside(&mut self, from: Position, right: bool, y: f64) -> Option<Position> {
        self.paragraph(from.node)?;
        let place = self.line_place(from.node, self.line_of_caret(from)?)?;
        let y = (y - self.top()) as f32;
        if let Some(cell) = self.cell_beside(from.node, right) {
            let leaf = self.blocks.first_leaf(cell)?;
            self.paragraph(leaf)?;
            let x = place.x + self.blocks.left_of(leaf) + JUST_INSIDE;
            return self.hit_test(Point { x, y });
        }
        let page = place.page?;
        let columns = self.blocks.area_of(from.node)?.columns;
        let column = if right {
            Some(place.column + 1).filter(|column| *column < columns)
        } else {
            place.column.checked_sub(1)
        }?;
        let stride = self.sheet.paper()?.column_stride(columns);
        let x = f32::from(column) * stride + JUST_INSIDE;
        let found = self.hit_test(Point { x, y })?;
        let reached = self.line_place(found.node, self.line_of_caret(found)?)?;
        (reached.column == column && reached.page == Some(page)).then_some(found)
    }

    fn cell_beside(&self, node: Id, right: bool) -> Option<Id> {
        self.blocks.ancestors(node).find_map(|id| {
            let cell = self.blocks.cell_frame(id)?.cell;
            let table = self.document.table_at(id)?;
            let column = if right {
                Some(cell.end_column()).filter(|next| *next < table.column_count())
            } else {
                cell.place.column.checked_sub(1)
            }?;
            let row = cell.place.row;
            table
                .nearest_cell(CellPlace { row, column })
                .map(|cell| cell.id)
        })
    }

    pub fn whole_lines_in_view(&self, above: f32, below: f32) -> Vec<Position> {
        let room = |wanted: f32, left: f64| f64::from(wanted).min(left.max(0.0));
        let top = self.top() + room(above, self.top());
        let bottom =
            self.top() + self.view_height() - room(below, self.furthest_top() - self.top());
        let pieces = self.things_in_view().own.pieces;
        let shown = self.shown(&pieces);
        let lines = shown.iter().flat_map(|shown| {
            let layout = shown.written.layout();
            let is_turned = shown.written.turned().is_some();
            let lines = shown
                .lines
                .clone()
                .take(if is_turned { 1 } else { usize::MAX });
            lines.filter_map(move |line| {
                let area = layout.lines().get(line)?;
                let area = shown.place(Rectangle::new(0.0, area.top, area.width, area.height));
                let from = shown.text_top + f64::from(area.y);
                let is_whole = from >= top && from + f64::from(area.height) <= bottom;
                is_whole.then(|| at(&shown.written, shown.node, layout.line_start(line)))
            })
        });
        lines.collect()
    }

    fn beside(&mut self, from: Position, right: bool) -> Option<Position> {
        let written = self.paragraph(from.node)?;
        let layout = written.layout();
        let line = layout.line_at(from.offset);
        if layout.has_only_left_to_right(line) {
            return self.character_beside(&written, from, right);
        }
        if let Some(offset) = layout.offset_beside(from.offset, right) {
            return Some(Position { offset, ..from });
        }
        let forward = right != layout.is_right_to_left();
        let next_line = if forward {
            Some(line + 1).filter(|&next| next < layout.lines().len())
        } else {
            line.checked_sub(1)
        };
        if let Some(next) = next_line {
            return Some(entered(&written, from.node, next, forward));
        }
        let node = self.neighbour(from.node, forward)?;
        let written = self.paragraph(node)?;
        let line = if forward {
            0
        } else {
            written.layout().lines().len() - 1
        };
        Some(entered(&written, node, line, forward))
    }

    fn character_beside(
        &self,
        written: &WrittenParagraph,
        from: Position,
        forward: bool,
    ) -> Option<Position> {
        let layout = written.layout();
        if forward && from.offset < layout.len() {
            let offset = layout.next_grapheme(from.offset);
            return Some(Position { offset, ..from });
        }
        if !forward && from.offset > CharOffset(0) {
            let offset = layout.previous_grapheme(from.offset);
            return Some(Position { offset, ..from });
        }
        self.edge_of_neighbour(from.node, forward)
    }

    fn word_beside(&mut self, from: Position, right: bool) -> Option<Position> {
        let written = self.paragraph(from.node)?;
        let layout = written.layout();
        let forward = right != layout.is_right_to_left();
        let offset = if forward {
            (from.offset < layout.len()).then(|| layout.next_word(from.offset))
        } else {
            (from.offset > CharOffset(0)).then(|| layout.previous_word(from.offset))
        };
        match offset {
            Some(offset) => Some(Position { offset, ..from }),
            None => self.edge_of_neighbour(from.node, forward),
        }
    }

    fn neighbour(&self, node: Id, forward: bool) -> Option<Id> {
        let neighbour = if forward {
            self.document.next_block(node)
        } else {
            self.document.previous_block(node)
        };
        neighbour.map(|node| node.id)
    }

    fn edge_of_neighbour(&self, node: Id, forward: bool) -> Option<Position> {
        let neighbour = self.document.node(self.neighbour(node, forward)?)?;
        let offset = if forward { 0 } else { neighbour.text_length() };
        Some(Position::new(neighbour.id, offset))
    }

    fn line_beside(&mut self, from: Position, down: bool, x: Option<f32>) -> Option<Position> {
        let x = x.or_else(|| self.caret_x(from))?;
        let written = self.paragraph(from.node)?;
        let layout = written.layout();
        let line = if down && written.contents().is_some() {
            layout.lines().len() - 1
        } else {
            layout.line_at(written.shown_offset(from.offset))
        };
        let next = if down {
            Some(line + 1).filter(|&next| next < layout.lines().len())
        } else {
            line.checked_sub(1)
        };
        if let Some(next) = next {
            return Some(self.hit_line(&written, from.node, next, x));
        }
        let Some(node) = self.blocks.leaf_beside(from.node, down, x) else {
            let end = if down { layout.len() } else { CharOffset(0) };
            return Some(at(&written, from.node, end));
        };
        let written = self.paragraph(node)?;
        let line = if down {
            0
        } else {
            written.layout().lines().len() - 1
        };
        Some(self.hit_line(&written, node, line, x))
    }

    fn hit_line(&self, written: &Arc<WrittenParagraph>, node: Id, line: usize, x: f32) -> Position {
        let shown = written
            .layout()
            .hit_test_line(line, x - self.text_left(node));
        at(written, node, shown)
    }

    fn page_beside(&mut self, from: Position, down: bool, x: Option<f32>) -> Option<Position> {
        let caret = self.caret_rectangle(from)?;
        let page = (self.view_height() as f32 - caret.height).max(caret.height);
        let middle = caret.y + caret.height / 2.0;
        let y = if down { middle + page } else { middle - page };
        let line = self.line_of_caret(from)?;
        let column = self.line_place(from.node, line)?.x;
        self.hit_test(Point {
            x: x.map_or(caret.x, |x| column + x),
            y,
        })
    }
}

fn at(written: &Arc<WrittenParagraph>, node: Id, shown: CharOffset) -> Position {
    Position {
        node,
        offset: written.document_offset(shown),
    }
}

fn entered(written: &Arc<WrittenParagraph>, node: Id, line: usize, forward: bool) -> Position {
    let layout = written.layout();
    let right = forward == layout.is_right_to_left();
    at(written, node, layout.outermost_offset(line, right))
}
