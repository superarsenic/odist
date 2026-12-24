use crate::document_layout::DocumentLayout;
use crate::written::WrittenParagraph;
use scribe_core::{CharOffset, Id, Position};
use scribe_scene::Point;
use std::sync::Arc;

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

    pub fn moved(&mut self, from: Position, movement: Movement, x: Option<f32>) -> Position {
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
        let line = layout.line_at(written.shown_offset(from.offset));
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
