use super::Engine;
use crate::Direction;
use crate::ex::{AddressRange, Substitution};
use crate::host::SearchQuery;
use crate::view::{Line, View};
use odist_core::edit::{self, TextReplacement};
use odist_core::{Position, Selection};
use odist_search::{Options, Pattern, SearchError};
use std::time::{Duration, Instant};

pub(super) const TIME_LIMIT: Duration = Duration::from_secs(2);
pub(super) const NO_SELECTED_LINES: &str = "No selected lines";
pub(super) const NO_PREVIOUS_SEARCH: &str = "No previous search";

struct Found {
    replacements: Vec<TextReplacement>,
    landing: Option<Position>,
}

impl Engine {
    pub(super) fn substitute(
        &mut self,
        view: &mut View<'_>,
        range: AddressRange,
        substitution: &Substitution,
    ) {
        let Some((first, last)) = self.lines_in(view, range) else {
            view.host.show_message(NO_SELECTED_LINES);
            self.fail();
            return;
        };
        let searched = searched(view, &substitution.pattern, substitution.match_case);
        let Some(query) = searched else {
            view.host.show_message(NO_PREVIOUS_SEARCH);
            self.fail();
            return;
        };
        match replacements_in(view, first, last, &query, substitution) {
            Err(error) => {
                view.host.show_message(&error.to_string());
                self.fail();
            }
            Ok(Found {
                replacements,
                landing: Some(landing),
            }) => {
                let count = replacements.len();
                let caret = Selection::at(view.cursor());
                let replacing = edit::replace_text(view.page.document(), caret, &replacements);
                self.commit(view, replacing);
                let line = view.line_at(landing);
                let position = view.first_text_of(line);
                view.place_cursor(position);
                view.host.show_message(&format!("{count} replaced"));
            }
            Ok(_) => {
                self.fail();
                let message = format!("Not found: {}", query.pattern);
                view.host.show_message(&message);
            }
        }
    }

    pub(super) fn lines_in(
        &mut self,
        view: &mut View<'_>,
        range: AddressRange,
    ) -> Option<(Line, Line)> {
        let first = self.line_of(view, range.first, false)?;
        let last = self.line_of(view, range.last, true)?;
        if (last.block, last.start) < (first.block, first.start) {
            let first = self.line_of(view, range.last, false)?;
            let last = self.line_of(view, range.first, true)?;
            return Some((first, last));
        }
        Some((first, last))
    }
}

pub(super) fn searched(
    view: &mut View<'_>,
    pattern: &str,
    match_case: Option<bool>,
) -> Option<SearchQuery> {
    let mut query = view.host.last_search();
    let is_new = !pattern.is_empty();
    if is_new {
        query = SearchQuery {
            pattern: pattern.to_owned(),
            options: Options {
                match_case: view.host.search_options().match_case,
                whole_word: false,
                regular_expression: true,
            },
        };
    } else if query.pattern.is_empty() {
        return None;
    }
    if let Some(match_case) = match_case {
        query.options.match_case = match_case;
    }
    if is_new {
        view.host.set_last_search(query.clone(), Direction::Forward);
    }
    Some(query)
}

pub(super) fn compiled(query: &SearchQuery) -> Result<Pattern, SearchError> {
    let options = Options {
        regular_expression: true,
        ..query.options
    };
    if query.options.regular_expression {
        Pattern::compile(&query.pattern, options)
    } else {
        Pattern::compile(&Pattern::escaped(&query.pattern), options)
    }
}

fn replacements_in(
    view: &mut View<'_>,
    first: Line,
    last: Line,
    query: &SearchQuery,
    substitution: &Substitution,
) -> Result<Found, SearchError> {
    let started = Instant::now();
    let pattern = compiled(query)?;
    let mut found = Found {
        replacements: Vec::new(),
        landing: None,
    };
    let mut replaced_line = None;
    for block in first.block..=last.block {
        if started.elapsed() > TIME_LIMIT {
            return Err(SearchError::TooComplex);
        }
        let changes = pattern.replace(view.page.text(block), &substitution.replacement)?;
        let length = view.page.length(block);
        let (mut inserted, mut removed) = (0, 0);
        for change in changes {
            let (start, end) = (change.range.start, change.range.end);
            let is_before = block == first.block && start.0 < first.start;
            let is_behind = block == last.block && last.end < length && start.0 >= last.end;
            if is_before || is_behind {
                continue;
            }
            let at = view.page.at(block, start.0);
            if !substitution.every_match {
                let line = view.line_at(at);
                if replaced_line.replace(line) == Some(line) {
                    continue;
                }
            }
            found.landing = Some(Position::new(at.node, start.0 + inserted - removed));
            inserted += u32::try_from(change.text.chars().count()).unwrap_or_default();
            removed += end.0 - start.0;
            found.replacements.push(TextReplacement {
                node: at.node,
                from: start,
                to: end,
                text: change.text,
            });
        }
    }
    Ok(found)
}
