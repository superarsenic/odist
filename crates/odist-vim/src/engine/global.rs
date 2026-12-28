use super::Engine;
use super::substituting::{NO_PREVIOUS_SEARCH, NO_SELECTED_LINES, TIME_LIMIT, compiled, searched};
use crate::command::Operator;
use crate::ex::{AddressRange, ExCommand, Global};
use crate::keys::parse_keys;
use crate::view::View;
use odist_core::Id;
use odist_search::{Pattern, SearchError};
use std::time::Instant;

impl Engine {
    pub(super) fn operate_on_range(
        &mut self,
        view: &mut View<'_>,
        range: AddressRange,
        operator: Operator,
        register: Option<char>,
    ) {
        let Some((first, last)) = self.lines_in(view, range) else {
            view.host.show_message(NO_SELECTED_LINES);
            self.fail();
            return;
        };
        let from = view.cursor();
        self.register = register;
        self.apply_to_lines(view, operator, first, last, from);
        if operator == Operator::Yank {
            self.land(view, from);
        }
        self.register = None;
    }

    pub(super) fn run_normal(
        &mut self,
        view: &mut View<'_>,
        range: Option<AddressRange>,
        keys: &str,
        is_mapped: bool,
    ) {
        let keys = parse_keys(keys);
        let Some(range) = range else {
            self.as_one_step(view, |engine, view| engine.play_now(view, keys, is_mapped));
            return;
        };
        let Some(paragraphs) = self.paragraphs_in(view, range) else {
            return;
        };
        self.as_one_step(view, |engine, view| {
            engine.visit(view, &paragraphs, |engine, view| {
                engine.play_now(view, keys.clone(), is_mapped);
            });
        });
    }

    pub(super) fn run_for_each(&mut self, view: &mut View<'_>, global: &Global) {
        let Some(query) = searched(view, &global.pattern, None) else {
            view.host.show_message(NO_PREVIOUS_SEARCH);
            self.fail();
            return;
        };
        let Some(paragraphs) = self.paragraphs_in(view, global.range) else {
            return;
        };
        let wanted = compiled(&query)
            .and_then(|pattern| matching(view, &paragraphs, &pattern, global.is_inverted));
        let paragraphs = match wanted {
            Ok(paragraphs) if paragraphs.is_empty() => {
                let message = if global.is_inverted {
                    format!("Found in every paragraph: {}", query.pattern)
                } else {
                    format!("Not found: {}", query.pattern)
                };
                view.host.show_message(&message);
                self.fail();
                return;
            }
            Ok(paragraphs) => paragraphs,
            Err(error) => {
                view.host.show_message(&error.to_string());
                self.fail();
                return;
            }
        };
        self.as_one_step(view, |engine, view| {
            engine.visit(view, &paragraphs, |engine, view| {
                engine.run_in_paragraph(view, &global.command);
            });
        });
    }

    fn run_in_paragraph(&mut self, view: &mut View<'_>, command: &ExCommand) {
        let number = view.page.index_of(view.cursor().node) + 1;
        self.run_ex(view, command.in_paragraph(number));
    }

    fn visit(
        &mut self,
        view: &mut View<'_>,
        paragraphs: &[Id],
        act: impl Fn(&mut Self, &mut View<'_>),
    ) {
        let mut has_failed_everywhere = true;
        for paragraph in paragraphs {
            if !view.page.holds(*paragraph) {
                continue;
            }
            if self.is_out_of_time(view) {
                return;
            }
            let start = view.first_text_of_block(view.page.index_of(*paragraph));
            view.place_cursor(start);
            self.begin_keys();
            act(self, view);
            has_failed_everywhere &= self.has_failed();
        }
        self.begin_keys();
        if has_failed_everywhere {
            self.fail();
        }
    }

    fn paragraphs_in(&mut self, view: &mut View<'_>, range: AddressRange) -> Option<Vec<Id>> {
        let Some((first, last)) = self.lines_in(view, range) else {
            view.host.show_message(NO_SELECTED_LINES);
            self.fail();
            return None;
        };
        let paragraphs = first.block..=last.block;
        Some(
            paragraphs
                .map(|block| view.page.at(block, 0).node)
                .collect(),
        )
    }
}

fn matching(
    view: &View<'_>,
    paragraphs: &[Id],
    pattern: &Pattern,
    is_inverted: bool,
) -> Result<Vec<Id>, SearchError> {
    let started = Instant::now();
    let mut found = Vec::new();
    for paragraph in paragraphs {
        if started.elapsed() > TIME_LIMIT {
            return Err(SearchError::TooComplex);
        }
        let text = view.page.text(view.page.index_of(*paragraph));
        if pattern.find(text)?.is_empty() == is_inverted {
            found.push(*paragraph);
        }
    }
    Ok(found)
}
