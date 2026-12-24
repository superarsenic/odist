use super::Engine;
use crate::command::{Extent, Motion, Object, Operator};
use crate::motions::{Reach, Target};
use crate::objects::object_range;
use crate::view::{Line, View};
use crate::words::{CharacterClass, WordKind, class_of, next_word_end};
use crate::{Direction, mode::Mode};
use scribe_core::{Position, Selection, StyleRef};

impl Engine {
    pub(super) fn operate(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        extent: Extent,
        count: Option<u32>,
    ) {
        let from = view.cursor();
        let times = count.unwrap_or(1).max(1);
        match extent {
            Extent::Object(object) => self.operate_on_object(view, operator, object, times),
            Extent::Lines => self.operate_on_lines(view, operator, times),
            Extent::Motion(Motion::WordStart(Direction::Forward, kind))
                if operator == Operator::Change && is_on_word(view, from, kind) =>
            {
                let end = self.end_of_changed_words(view, from, kind, times);
                self.apply_to_target(view, operator, from, Target::new(end, Reach::Inclusive));
            }
            Extent::Motion(motion) => {
                if let Some(target) = self.operator_target(view, from, motion, count) {
                    self.apply_to_target(view, operator, from, target);
                }
            }
        }
    }

    pub(super) fn operate_on_lines(&mut self, view: &mut View<'_>, operator: Operator, count: u32) {
        let from = view.cursor();
        let first = view.line_at(from);
        let further = i32::try_from(count.max(1) - 1).unwrap_or(i32::MAX);
        let last = view.lines_away(first, further);
        self.apply_to_lines(view, operator, first, last, from);
    }

    pub(super) fn operate_on_selection(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        visual: Selection,
    ) {
        let (start, end) = view.page.in_order(visual.anchor, visual.caret);
        let is_linewise = self.mode == Mode::VisualLine;
        self.enter(Mode::Normal);
        if is_linewise {
            let (first, last) = (view.line_at(start), view.line_at(end));
            self.apply_to_lines(view, operator, first, last, start);
        } else {
            let end = view.after(end);
            self.apply_to_characters(view, operator, start, end);
        }
    }

    pub(super) fn apply_to_target(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        from: Position,
        target: Target,
    ) {
        let (start, mut end) = view.page.in_order(from, target.position);
        match target.reach {
            Reach::Paragraphs => {
                let (first, last) = (view.page.index_of(start.node), view.page.index_of(end.node));
                self.apply_to_paragraphs(view, operator, first, last, from);
            }
            Reach::Lines => {
                let (first, last) = (view.line_at(start), view.line_at(end));
                self.apply_to_lines(view, operator, first, last, from);
            }
            Reach::Inclusive => {
                end = view.after(end);
                self.apply_to_characters(view, operator, start, end);
            }
            Reach::Exclusive => {
                let block = view.page.index_of(end.node);
                if end.offset.0 == 0 && block > view.page.index_of(start.node) {
                    end = view.page.at(block - 1, view.page.length(block - 1));
                }
                self.apply_to_characters(view, operator, start, end);
            }
        }
    }

    pub(super) fn apply_to_characters(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        start: Position,
        end: Position,
    ) {
        match operator {
            Operator::Yank | Operator::Indent | Operator::Outdent => {
                self.explain_missing_edit(view);
                self.land(view, start);
            }
            Operator::ClearFormatting => {
                self.clear_formatting(view, start, end, false);
                self.land(view, start);
            }
            Operator::LowerCase | Operator::UpperCase | Operator::SwitchCase => {
                self.change_case(view, operator, start, end);
                self.land(view, start);
            }
            Operator::Delete | Operator::Change => {
                self.delete(view, start, end);
                let start = if view.page.holds(start.node) {
                    start
                } else {
                    view.cursor()
                };
                if operator == Operator::Change {
                    self.enter_insert(view, start);
                } else {
                    self.land(view, start);
                }
            }
        }
    }

    fn apply_to_lines(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        first: Line,
        last: Line,
        from: Position,
    ) {
        let is_whole = first.start == 0 && last.end >= view.page.length(last.block);
        if is_whole {
            self.apply_to_paragraphs(view, operator, first.block, last.block, from);
            return;
        }
        let start = view.start_of(first);
        let end = view.page.at(last.block, last.end);
        let landing = if view.line_at(from) == first {
            from
        } else {
            view.first_text_of(first)
        };
        match operator {
            Operator::Change => {
                let end = view.text_end_of(last);
                self.apply_to_characters(view, operator, start, end);
            }
            Operator::Delete => self.delete_lines(view, first, last),
            _ => {
                self.apply_to_characters(view, operator, start, end);
                self.land(view, landing);
            }
        }
    }

    fn delete_lines(&mut self, view: &mut View<'_>, first: Line, last: Line) {
        let ends_inside = last.end < view.page.length(last.block);
        let landing = if ends_inside && last.block != first.block {
            view.page.at(last.block, 0)
        } else if ends_inside || last.block == view.page.last() {
            view.start_of(first)
        } else {
            view.page.at(last.block + 1, 0)
        };
        self.remove_lines(view, first, last);
        let landing = if view.page.holds(landing.node) {
            view.on_character(landing)
        } else {
            view.cursor()
        };
        let line = view.line_at(landing);
        let position = view.first_text_of(line);
        self.land(view, position);
    }

    fn apply_to_paragraphs(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        first: usize,
        last: usize,
        from: Position,
    ) {
        let start = view.page.at(first, 0);
        let end = view.page.at(last, view.page.length(last));
        let landing = if from.node == start.node {
            from
        } else {
            view.first_text_of_block(first)
        };
        match operator {
            Operator::Delete => {
                let removal = scribe_core::edit::remove_blocks(
                    view.page.document(),
                    Selection::at(from),
                    start.node,
                    end.node,
                );
                self.commit(view, removal);
                let block = view.page.index_of(view.cursor().node);
                let position = view.first_text_of_block(block);
                self.land(view, position);
            }
            Operator::ClearFormatting => {
                self.clear_formatting(view, start, end, true);
                self.land(view, landing);
            }
            Operator::Change => self.apply_to_characters(view, operator, start, end),
            _ => {
                self.apply_to_characters(view, operator, start, end);
                self.land(view, landing);
            }
        }
    }

    fn operate_on_object(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        object: Object,
        count: u32,
    ) {
        let from = view.cursor();
        let levels = |style: StyleRef| view.host.heading_level(style);
        let Some(range) = object_range(&view.page, from, object, count, &levels) else {
            return;
        };
        if range.linewise {
            let first = view.page.index_of(range.start.node);
            let last = view.page.index_of(range.end.node);
            self.apply_to_paragraphs(view, operator, first, last, from);
        } else {
            self.apply_to_characters(view, operator, range.start, range.end);
        }
    }

    fn end_of_changed_words(
        &self,
        view: &View<'_>,
        from: Position,
        kind: WordKind,
        count: u32,
    ) -> Position {
        let text = view.page.characters(view.page.index_of(from.node));
        let class = |at: u32| {
            text.get(at as usize)
                .map(|character| class_of(*character, kind))
        };
        let is_last_of_word = class(from.offset.0) != class(from.offset.0 + 1);
        let mut end = from;
        for word in 0..count {
            if word > 0 || !is_last_of_word {
                end = next_word_end(&view.page, end, kind);
            }
        }
        end
    }
}

fn is_on_word(view: &View<'_>, at: Position, kind: WordKind) -> bool {
    let text = view.page.characters(view.page.index_of(at.node));
    text.get(at.offset.0 as usize)
        .is_some_and(|character| class_of(*character, kind) != CharacterClass::Blank)
}
