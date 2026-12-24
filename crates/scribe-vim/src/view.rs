use crate::graphemes;
use crate::host::Host;
use crate::page::Page;
use crate::sentences::is_space;
use scribe_core::{LINE_BREAK, Position, Selection};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub block: usize,
    pub start: u32,
    pub end: u32,
}

pub fn is_line_space(character: char) -> bool {
    is_space(character) || character == LINE_BREAK
}

pub struct View<'h> {
    pub host: &'h mut dyn Host,
    pub page: Page,
}

impl<'h> View<'h> {
    pub fn of(host: &'h mut dyn Host) -> Option<Self> {
        let page = Page::of(host.document())?;
        Some(Self { host, page })
    }

    pub fn reload(&mut self) {
        if let Some(page) = Page::of(self.host.document()) {
            self.page = page;
        }
    }

    pub fn cursor(&self) -> Position {
        self.host.selection().caret
    }

    pub fn place_cursor(&mut self, position: Position) {
        self.host.set_selection(Selection::at(position));
    }

    pub fn line_at(&mut self, position: Position) -> Line {
        let line = self.host.display_line_at(position);
        Line {
            block: self.page.index_of(position.node),
            start: line.start.0,
            end: line.end.0,
        }
    }

    pub fn is_on_same_line(&mut self, one: Position, other: Position) -> bool {
        if one.node != other.node || !self.page.holds(one.node) {
            return false;
        }
        let (one, other) = (self.on_character(one), self.on_character(other));
        self.line_at(one) == self.line_at(other)
    }

    pub fn lines_away(&mut self, from: Line, lines: i32) -> Line {
        let mut line = from;
        for _ in 0..lines.unsigned_abs() {
            let beside = if lines > 0 {
                self.start_of_line_after(line)
            } else {
                self.end_of_line_before(line)
            };
            let Some(beside) = beside else {
                break;
            };
            line = self.line_at(beside);
        }
        line
    }

    pub fn start_of(&self, line: Line) -> Position {
        self.page.at(line.block, line.start)
    }

    pub fn text_end_of(&self, line: Line) -> Position {
        let mut end = line.end;
        if end < self.page.length(line.block) {
            let text = self.page.characters(line.block);
            let is_space_at = |at: u32| {
                let character = text.get(at as usize).copied();
                character.is_some_and(is_line_space)
            };
            while end > line.start && is_space_at(end - 1) {
                end -= 1;
            }
        }
        self.page.at(line.block, end)
    }

    pub fn first_text_of(&self, line: Line) -> Position {
        let text = self.page.characters(line.block);
        let first =
            (line.start..line.end).find(|at| text.get(*at as usize).is_some_and(|c| !is_space(*c)));
        let offset = match first {
            Some(offset) => offset,
            None if line.end < self.page.length(line.block) => line.start,
            None => line.end,
        };
        let last = self.last_character_of(line.block);
        self.page.at(line.block, offset.min(last))
    }

    pub fn first_text_of_block(&self, block: usize) -> Position {
        self.first_text_of(Line {
            block,
            start: 0,
            end: self.page.length(block),
        })
    }

    pub fn last_character_of(&self, block: usize) -> u32 {
        graphemes::previous(self.page.text(block), self.page.length(block))
    }

    pub fn on_character(&self, position: Position) -> Position {
        let last = self.last_character_of(self.page.index_of(position.node));
        Position::new(position.node, position.offset.0.min(last))
    }

    pub fn after(&self, position: Position) -> Position {
        let text = self.page.text(self.page.index_of(position.node));
        Position::new(position.node, graphemes::next(text, position.offset.0))
    }

    pub fn before(&self, position: Position) -> Position {
        let text = self.page.text(self.page.index_of(position.node));
        Position::new(position.node, graphemes::previous(text, position.offset.0))
    }

    fn start_of_line_after(&self, line: Line) -> Option<Position> {
        if line.end < self.page.length(line.block) {
            Some(self.page.at(line.block, line.end))
        } else {
            (line.block < self.page.last()).then(|| self.page.at(line.block + 1, 0))
        }
    }

    fn end_of_line_before(&self, line: Line) -> Option<Position> {
        if line.start > 0 {
            return Some(self.page.at(line.block, line.start - 1));
        }
        let block = line.block.checked_sub(1)?;
        Some(self.page.at(block, self.page.length(block)))
    }
}
