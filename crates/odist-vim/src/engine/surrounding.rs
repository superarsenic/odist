use super::{Engine, run_named};
use crate::keys::OPERATOR;
use crate::objects::{Enclosed, enclosing_pair};
use crate::surroundings::{Surrounding, removes_spaces, surrounding_of};
use crate::view::View;
use odist_core::edit::{self, TextReplacement};
use odist_core::{Document, Id, Look, Marks, Position, Selection, Transaction};
use std::sync::Arc;

impl Engine {
    pub fn operator_command(&self) -> Option<&str> {
        self.operator_command.as_deref()
    }

    pub(super) fn wait_for_operator(&mut self, view: &mut View<'_>, command: &str) {
        self.follow_selection(view);
        if self.pending.is_empty() && !self.mode.is_visual() {
            self.adopt_selection(view);
        }
        self.operator_command = Some(Arc::from(command));
        self.feed_mode(view, OPERATOR);
    }

    pub(super) fn run_on(&mut self, view: &mut View<'_>, start: Position, end: Position) {
        let Some(command) = self.operator_command.clone() else {
            return;
        };
        let before = view.page.document().clone();
        view.host.set_selection(Selection {
            anchor: start,
            caret: end,
        });
        run_named(view, &command);
        self.keeps_selection = *view.page.document() == before;
        self.land(view, start);
    }

    pub(super) fn surround(
        &mut self,
        view: &mut View<'_>,
        start: Position,
        end: Position,
        sign: char,
    ) {
        let Some((start, end)) = without_outer_spaces(view, start, end) else {
            self.land(view, start);
            self.fail();
            return;
        };
        match surrounding_of(sign) {
            Some(Surrounding::Look(look)) => {
                self.change_look(view, start, end, &|before| before.with(look));
            }
            Some(Surrounding::Text { before, after }) => {
                let adding = [(start, before), (end, after)];
                let adding = adding.map(|(at, text)| replacement(at.node, at, at, text));
                let caret = Selection::at(view.cursor());
                let adding = edit::replace_text(view.page.document(), caret, &adding);
                self.commit(view, adding);
            }
            None => self.fail(),
        }
        self.land(view, start);
    }

    pub(super) fn remove_surrounding(&mut self, view: &mut View<'_>, sign: char, count: u32) {
        match self.take_surrounding(view, sign, count) {
            Some((start, _)) => self.land(view, start),
            None => self.fail(),
        }
    }

    pub(super) fn change_surrounding(
        &mut self,
        view: &mut View<'_>,
        old: char,
        new: char,
        count: u32,
    ) {
        if surrounding_of(new).is_none() {
            self.fail();
            return;
        }
        self.as_one_step(view, |engine, view| {
            match engine.take_surrounding(view, old, count) {
                Some((start, end)) => engine.surround(view, start, end, new),
                None => engine.fail(),
            }
        });
    }

    fn take_surrounding(
        &mut self,
        view: &mut View<'_>,
        sign: char,
        count: u32,
    ) -> Option<(Position, Position)> {
        let from = view.cursor();
        if let Some(Surrounding::Look(look)) = surrounding_of(sign) {
            let (start, end) = span_with(view.page.document(), from, look)?;
            self.change_look(view, start, end, &|before| before.without(look));
            return Some((start, end));
        }
        let text = view.page.characters(view.page.index_of(from.node));
        let Enclosed { open, close } =
            enclosing_pair(&text, from.offset.0 as usize, sign, count.max(1) as usize)?;
        let (mut inner_start, mut inner_end) = (open + 1, close);
        if removes_spaces(sign) {
            let is_space = |at: usize| text[at] == ' ';
            while inner_start < inner_end && is_space(inner_start) {
                inner_start += 1;
            }
            while inner_end > inner_start && is_space(inner_end - 1) {
                inner_end -= 1;
            }
        }
        let at = |offset: usize| {
            let offset = u32::try_from(offset).ok()?;
            Some(Position::new(from.node, offset))
        };
        let removing = [
            replacement(from.node, at(open)?, at(inner_start)?, String::new()),
            replacement(from.node, at(inner_end)?, at(close + 1)?, String::new()),
        ];
        let kept = inner_end - inner_start;
        let caret = Selection::at(from);
        let removing = edit::replace_text(view.page.document(), caret, &removing);
        self.commit(view, removing);
        Some((at(open)?, at(open + kept)?))
    }

    fn change_look(
        &mut self,
        view: &mut View<'_>,
        start: Position,
        end: Position,
        change: &dyn Fn(Look) -> Look,
    ) {
        let range = Selection {
            anchor: start,
            caret: end,
        };
        let shown = view.host.selection();
        let changing = edit::change_formatting(view.page.document(), range, &|_, marks| Marks {
            look: change(marks.look),
            ..marks.clone()
        });
        self.commit(
            view,
            Transaction {
                selection_before: Some(shown),
                selection_after: Some(shown),
                ..changing
            },
        );
    }
}

fn replacement(node: Id, from: Position, to: Position, text: String) -> TextReplacement {
    TextReplacement {
        node,
        from: from.offset,
        to: to.offset,
        text,
    }
}

fn without_outer_spaces(
    view: &View<'_>,
    start: Position,
    end: Position,
) -> Option<(Position, Position)> {
    let first = view.page.characters(view.page.index_of(start.node));
    let last = view.page.characters(view.page.index_of(end.node));
    let limit = |position: Position, text: &[char]| (position.offset.0 as usize).min(text.len());
    let begins = limit(start, &first);
    let ends = limit(end, &last);
    let is_space = |character: &&char| character.is_whitespace();
    let skipped = first[begins..].iter().take_while(is_space).count();
    let dropped = last[..ends].iter().rev().take_while(is_space).count();
    let start = Position::new(start.node, u32::try_from(begins + skipped).ok()?);
    let end = Position::new(end.node, u32::try_from(ends - dropped).ok()?);
    view.page.is_before(start, end).then_some((start, end))
}

fn span_with(document: &Document, at: Position, look: Look) -> Option<(Position, Position)> {
    let text = document.node(at.node)?.text()?;
    let mut spans: Vec<(u32, u32)> = Vec::new();
    let mut start = 0;
    for run in text.runs() {
        let end = start + run.length;
        if run.marks.look.contains(look) {
            match spans.last_mut().filter(|span| span.1 == start) {
                Some(span) => span.1 = end,
                None => spans.push((start, end)),
            }
        }
        start = end;
    }
    let (from, to) = spans
        .into_iter()
        .find(|(from, to)| (*from..*to).contains(&at.offset.0))?;
    Some((Position::new(at.node, from), Position::new(at.node, to)))
}
