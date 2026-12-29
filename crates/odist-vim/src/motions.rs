use crate::Direction;
use crate::brackets::matching_bracket;
use crate::command::{Find, Motion, VerticalStep};
use crate::finding::find_in;
use crate::headings::heading_away;
use crate::host::SearchQuery;
use crate::sentences::sentence_away;
use crate::tables::cell_away;
use crate::view::View;
use crate::words::{
    CharacterClass, WordKind, class_of, next_word_end, next_word_start, previous_word_end,
    previous_word_start,
};
use odist_core::{Id, NodeKind, Position, StyleRef, TableExtent};
use odist_search::Options;

pub const DISPLAY_LINES_OPTION: &str = "displaylines";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Exclusive,
    Inclusive,
    Lines,
    Paragraphs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub position: Position,
    pub reach: Reach,
}

impl Target {
    pub const fn new(position: Position, reach: Reach) -> Self {
        Self { position, reach }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Purpose {
    pub for_operator: bool,
    pub may_stand_after_text: bool,
}

pub struct Mover<'v, 'h> {
    pub view: &'v mut View<'h>,
    pub from: Position,
    pub count: Option<u32>,
    pub purpose: Purpose,
}

impl Mover<'_, '_> {
    pub fn target(mut self, motion: Motion) -> Option<Target> {
        let exclusive = |position| Some(Target::new(position, Reach::Exclusive));
        let times = self.times();
        match motion {
            Motion::Character(direction) => exclusive(self.characters_away(direction)),
            Motion::Vertical(direction, step) => self.vertical(direction, step),
            Motion::HalfPage(_) if self.purpose.for_operator => None,
            Motion::HalfPage(direction) => exclusive(
                self.view
                    .host
                    .scroll_half_page(self.from, direction, self.count),
            ),
            Motion::NextLine => {
                let line = self.view.line_at(self.from);
                let line = self
                    .view
                    .lines_away(line, signed(Direction::Forward, times));
                Some(Target::new(self.view.first_text_of(line), Reach::Lines))
            }
            Motion::LineStart => {
                let line = self.view.line_at(self.from);
                exclusive(self.view.start_of(line))
            }
            Motion::LineText => {
                let line = self.view.line_at(self.from);
                exclusive(self.view.first_text_of(line))
            }
            Motion::LineEnd => exclusive(self.line_end()),
            Motion::ParagraphStart => exclusive(Position::new(self.from.node, 0)),
            Motion::ParagraphEnd => exclusive(self.paragraph_end()),
            Motion::WordStart(Direction::Forward, kind) => {
                exclusive(self.repeated(kind, next_word_start))
            }
            Motion::WordStart(Direction::Backward, kind) => {
                exclusive(self.repeated(kind, previous_word_start))
            }
            Motion::WordEnd(direction, kind) => {
                let step = match direction {
                    Direction::Forward => next_word_end,
                    Direction::Backward => previous_word_end,
                };
                Some(Target::new(self.repeated(kind, step), Reach::Inclusive))
            }
            Motion::Sentence(direction) => {
                exclusive(sentence_away(&self.view.page, self.from, direction, times))
            }
            Motion::Paragraph(direction) => exclusive(self.paragraphs_away(direction)),
            Motion::Column(direction) => {
                let beside = self
                    .view
                    .host
                    .column_move(self.from, signed(direction, times));
                exclusive(beside).filter(|target| target.position != self.from)
            }
            Motion::FirstLine | Motion::LastLine => Some(self.line_of_document(motion)),
            Motion::Find(find) => self.found(find, false),
            Motion::MatchingBracket => {
                let block = self.block();
                let text = self.view.page.characters(block);
                let found = matching_bracket(&text, self.from.offset.0 as usize)?;
                Some(Target::new(self.in_block(found)?, Reach::Inclusive))
            }
            Motion::Heading(direction) => self.heading(direction, false),
            Motion::HeadingOfSameLevel(direction) => self.heading(direction, true),
            Motion::Table(direction) => self.table(direction),
            Motion::Screen(place) => {
                let position = self.view.host.screen_line(place, times - 1);
                let line = self.view.line_at(position);
                Some(Target::new(self.view.first_text_of(line), Reach::Lines))
            }
            Motion::WordUnderCursor(direction) => exclusive(self.search_word(direction)?),
            Motion::SearchMatch { reversed } => {
                exclusive(self.view.host.repeat_search(self.from, reversed, times)?)
            }
            Motion::Footnote(direction) => exclusive(self.footnote_away(direction)?),
            Motion::UnknownWord(direction) => exclusive(
                self.view
                    .host
                    .unknown_word_from(self.from, direction, times)?,
            ),
            Motion::Row(_) | Motion::Cell(_) if self.purpose.for_operator => None,
            Motion::Row(direction) => exclusive(self.cell_away(TableExtent::Row, direction)?),
            Motion::Cell(direction) => exclusive(self.cell_away(TableExtent::Cell, direction)?),
            Motion::RepeatFind { .. } | Motion::Mark { .. } => None,
        }
    }

    pub fn repeated_find(self, find: Find) -> Option<Target> {
        self.found(find, true)
    }

    fn times(&self) -> u32 {
        self.count.unwrap_or(1).max(1)
    }

    fn block(&self) -> usize {
        self.view.page.index_of(self.from.node)
    }

    fn in_block(&self, offset: usize) -> Option<Position> {
        Some(Position::new(self.from.node, u32::try_from(offset).ok()?))
    }

    fn last_place_in(&self, block: usize) -> u32 {
        if self.purpose.may_stand_after_text || self.purpose.for_operator {
            self.view.page.length(block)
        } else {
            self.view.last_character_of(block)
        }
    }

    fn characters_away(&self, direction: Direction) -> Position {
        let mut position = self.from;
        for _ in 0..self.times() {
            let last = self.last_place_in(self.view.page.index_of(position.node));
            let is_at_edge = match direction {
                Direction::Forward => position.offset.0 >= last,
                Direction::Backward => position.offset.0 == 0,
            };
            let next = match direction {
                _ if is_at_edge => self.cell_beside(position, direction),
                Direction::Forward => Some(self.view.after(position)),
                Direction::Backward => Some(self.view.before(position)),
            };
            let Some(next) = next else {
                break;
            };
            position = next;
        }
        position
    }

    fn cell_beside(&self, from: Position, direction: Direction) -> Option<Position> {
        if self.purpose.for_operator {
            return None;
        }
        let page = &self.view.page;
        let beside = cell_away(page, from, TableExtent::Column, direction, 1)?;
        if direction.is_forward() {
            return Some(beside);
        }
        let last = self.view.last_character_of(page.index_of(beside.node));
        Some(Position::new(beside.node, last))
    }

    fn cell_away(&self, step: TableExtent, direction: Direction) -> Option<Position> {
        cell_away(&self.view.page, self.from, step, direction, self.times())
    }

    fn footnote_away(&self, direction: Direction) -> Option<Position> {
        let page = &self.view.page;
        let marks = page.document().footnote_marks().into_iter();
        let mut beyond: Vec<Position> = marks
            .map(|(_, place)| place)
            .filter(|place| match direction {
                Direction::Forward => page.is_before(self.from, *place),
                Direction::Backward => page.is_before(*place, self.from),
            })
            .collect();
        if !direction.is_forward() {
            beyond.reverse();
        }
        let nearest = (self.times() as usize).min(beyond.len());
        beyond.get(nearest.checked_sub(1)?).copied()
    }

    fn vertical(&mut self, direction: Direction, step: VerticalStep) -> Option<Target> {
        let uses_display_lines = self.view.host.option(DISPLAY_LINES_OPTION).unwrap_or(true);
        if uses_display_lines == (step == VerticalStep::Other) {
            return self.paragraph_below_or_above(direction);
        }
        let lines = signed(direction, self.times());
        if !self.purpose.for_operator {
            let position = self.view.host.display_line_move(self.from, lines);
            return Some(Target::new(position, Reach::Exclusive));
        }
        let line = self.view.line_at(self.from);
        let target = self.view.lines_away(line, lines);
        (target != line).then(|| Target::new(self.view.start_of(target), Reach::Lines))
    }

    fn paragraph_below_or_above(&self, direction: Direction) -> Option<Target> {
        let here = self.block();
        let steps = self.times() as usize;
        let block = match direction {
            Direction::Forward => here.saturating_add(steps).min(self.view.page.last()),
            Direction::Backward => here.saturating_sub(steps),
        };
        let offset = self.from.offset.0.min(self.last_character_place(block));
        (block != here).then(|| Target::new(self.view.page.at(block, offset), Reach::Paragraphs))
    }

    fn last_character_place(&self, block: usize) -> u32 {
        if self.purpose.may_stand_after_text {
            self.view.page.length(block)
        } else {
            self.view.last_character_of(block)
        }
    }

    fn line_end(&mut self) -> Position {
        let line = self.view.line_at(self.from);
        let line = self
            .view
            .lines_away(line, signed(Direction::Forward, self.times() - 1));
        let end = self.view.text_end_of(line);
        let stands_after_text = self.purpose.for_operator || self.purpose.may_stand_after_text;
        if stands_after_text || end.offset.0 <= line.start {
            end
        } else {
            self.view.before(end)
        }
    }

    fn paragraph_end(&self) -> Position {
        let further = self.times() as usize - 1;
        let block = (self.block() + further).min(self.view.page.last());
        self.view.page.at(block, self.last_place_in(block))
    }

    fn repeated(
        &self,
        kind: WordKind,
        step: fn(&crate::page::Page, Position, WordKind) -> Position,
    ) -> Position {
        let mut position = self.from;
        for _ in 0..self.times() {
            let next = step(&self.view.page, position, kind);
            if next == position {
                break;
            }
            position = next;
        }
        position
    }

    fn paragraphs_away(&self, direction: Direction) -> Position {
        let page = &self.view.page;
        let here = self.block();
        let steps = self.times() as usize;
        match direction {
            Direction::Forward if here.saturating_add(steps) > page.last() => {
                page.at(page.last(), page.length(page.last()))
            }
            Direction::Forward => page.at(here + steps, 0),
            Direction::Backward => {
                let own_start = usize::from(self.from.offset.0 > 0);
                page.at(here.saturating_sub(steps - own_start), 0)
            }
        }
    }

    fn line_of_document(&mut self, motion: Motion) -> Target {
        let last = self.view.page.last();
        let position = match self.count {
            Some(number) => {
                let block = (number as usize).saturating_sub(1).min(last);
                self.view.first_text_of_block(block)
            }
            None => {
                let edge = if motion == Motion::FirstLine {
                    self.view.page.at(0, 0)
                } else {
                    self.view.page.at(last, self.view.page.length(last))
                };
                let line = self.view.line_at(edge);
                self.view.first_text_of(line)
            }
        };
        Target::new(position, Reach::Lines)
    }

    fn found(&self, find: Find, repeating: bool) -> Option<Target> {
        let text = self.view.page.characters(self.block());
        let from = self.from.offset.0 as usize;
        let found = find_in(&text, from, find, self.times(), repeating)?;
        let reach = if find.direction.is_forward() {
            Reach::Inclusive
        } else {
            Reach::Exclusive
        };
        Some(Target::new(self.in_block(found)?, reach))
    }

    fn heading(&self, direction: Direction, same_level: bool) -> Option<Target> {
        let levels = |style: StyleRef| self.view.host.heading_level(style);
        let (page, times) = (&self.view.page, self.times());
        heading_away(page, self.from, direction, times, same_level, &levels)
            .map(|position| Target::new(position, Reach::Exclusive))
    }

    fn table(&self, direction: Direction) -> Option<Target> {
        let document = self.view.page.document();
        let here = self.block();
        let mut starts: Vec<usize> = Vec::new();
        let mut last_seen: Vec<Id> = Vec::new();
        for (block, node) in document.blocks().enumerate() {
            let around: Vec<Id> = document
                .ancestors(node.id)
                .filter(|holder| holder.kind == NodeKind::Table)
                .map(|holder| holder.id)
                .collect();
            let is_beyond = match direction {
                Direction::Forward => block > here,
                Direction::Backward => block < here,
            };
            if is_beyond && around.iter().any(|table| !last_seen.contains(table)) {
                starts.push(block);
            }
            last_seen = around;
        }
        if direction == Direction::Backward {
            starts.reverse();
        }
        let block = starts.into_iter().take(self.times() as usize).next_back()?;
        Some(Target::new(self.view.page.at(block, 0), Reach::Exclusive))
    }

    fn search_word(&mut self, direction: Direction) -> Option<Position> {
        let line = self.view.line_at(self.from);
        let text = self.view.page.characters(line.block);
        let is_word = |at: &usize| {
            text.get(*at)
                .is_some_and(|c| class_of(*c, WordKind::Word) == CharacterClass::Word)
        };
        let from = self.from.offset.0 as usize;
        let Some(on_word) = (from..line.end as usize).find(is_word) else {
            self.view.host.show_message("No word under the cursor");
            return None;
        };
        let start = (0..on_word).rev().take_while(is_word).last();
        let start = start.unwrap_or(on_word);
        let query = SearchQuery {
            pattern: text[start..]
                .iter()
                .enumerate()
                .take_while(|(at, _)| is_word(&(start + at)))
                .map(|(_, character)| character)
                .collect(),
            options: Options {
                match_case: self.view.host.search_options().match_case,
                whole_word: true,
                regular_expression: false,
            },
        };
        self.view.host.set_last_search(query, direction);
        let start = self.in_block(start)?;
        self.view.host.repeat_search(start, false, self.times())
    }
}

pub fn signed(direction: Direction, count: u32) -> i32 {
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    match direction {
        Direction::Forward => count,
        Direction::Backward => -count,
    }
}
