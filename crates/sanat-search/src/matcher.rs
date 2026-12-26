use crate::SearchError;
use fancy_regex::{CompileError, Error, Regex, RegexBuilder, RegexInput, RuntimeError};
use std::ops::Range;
use std::time::{Duration, Instant};

const TIME_LIMIT_PER_PARAGRAPH: Duration = Duration::from_millis(500);
const QUICK_BACKTRACK_LIMIT: usize = 1_000;
const BACKTRACK_LIMIT: usize = 1_000_000;
const ORDINARY_LENGTH: usize = 2_000;
const LARGEST_PROGRAM: usize = 50_000;

pub type Found<R> = fancy_regex::Result<Option<(R, Range<usize>)>>;

#[derive(Clone, Debug)]
pub struct Matcher {
    expression: String,
    match_case: bool,
    quick: Regex,
    careful: Regex,
}

impl Matcher {
    pub fn compile(expression: String, match_case: bool) -> Result<Self, SearchError> {
        Ok(Self {
            quick: build(&expression, match_case, QUICK_BACKTRACK_LIMIT)?,
            careful: build(&expression, match_case, BACKTRACK_LIMIT)?,
            expression,
            match_case,
        })
    }

    pub fn regex(&self) -> &Regex {
        &self.quick
    }

    pub fn all<'t, R>(
        &self,
        text: &'t str,
        search: impl Fn(&Regex, RegexInput<'t, str>) -> Found<R>,
    ) -> Result<Vec<R>, SearchError> {
        let mut walk = Walk {
            matcher: self,
            text,
            search,
            started: Instant::now(),
            stepwise: None,
        };
        let mut results = Vec::new();
        let mut last_end = None;
        let mut place = Some(0);
        let mut follows_match = true;
        while let Some(start) = place {
            let Some((result, range)) = walk.next_from(start, follows_match)? else {
                break;
            };
            let is_empty = range.is_empty();
            follows_match = !is_empty || range.end != start;
            place = if is_empty {
                next_place(text, range.end)
            } else {
                Some(range.end)
            };
            if !is_empty || last_end != Some(range.end) {
                results.push(result);
                last_end = Some(range.end);
            }
        }
        Ok(results)
    }

    fn careful_for(&self, text: &str) -> Result<Regex, SearchError> {
        if text.len() <= ORDINARY_LENGTH {
            return Ok(self.careful.clone());
        }
        let limit = BACKTRACK_LIMIT / text.len().div_ceil(ORDINARY_LENGTH);
        build(&self.expression, self.match_case, limit.max(1))
    }
}

struct Walk<'m, 't, S> {
    matcher: &'m Matcher,
    text: &'t str,
    search: S,
    started: Instant,
    stepwise: Option<Regex>,
}

impl<'t, R, S: Fn(&Regex, RegexInput<'t, str>) -> Found<R>> Walk<'_, 't, S> {
    fn next_from(
        &mut self,
        start: usize,
        follows_match: bool,
    ) -> Result<Option<(R, Range<usize>)>, SearchError> {
        self.check_time()?;
        if self.stepwise.is_none() {
            let found = (self.search)(&self.matcher.quick, self.input(start, follows_match));
            if !is_out_of_steps(&found) {
                return found.map_err(|_| SearchError::TooComplex);
            }
            self.stepwise = Some(self.matcher.careful_for(self.text)?);
        }
        self.step_from(start, follows_match)
    }

    fn step_from(
        &self,
        start: usize,
        follows_match: bool,
    ) -> Result<Option<(R, Range<usize>)>, SearchError> {
        let Some(regex) = &self.stepwise else {
            return Ok(None);
        };
        let mut place = Some(start);
        while let Some(from) = place {
            self.check_time()?;
            let input = self.input(from, follows_match && from == start);
            let found = (self.search)(regex, input.anchored(true));
            if let Some(found) = found.map_err(|_| SearchError::TooComplex)? {
                return Ok(Some(found));
            }
            place = next_place(self.text, from);
        }
        Ok(None)
    }

    fn input(&self, start: usize, follows_match: bool) -> RegexInput<'t, str> {
        RegexInput::new(self.text)
            .from_pos(start)
            .continue_from_previous_match_end(follows_match)
    }

    fn check_time(&self) -> Result<(), SearchError> {
        if self.started.elapsed() > TIME_LIMIT_PER_PARAGRAPH {
            Err(SearchError::TooComplex)
        } else {
            Ok(())
        }
    }
}

fn next_place(text: &str, from: usize) -> Option<usize> {
    let character = text.get(from..)?.chars().next()?;
    Some(from + character.len_utf8())
}

fn is_out_of_steps<R>(found: &Found<R>) -> bool {
    matches!(
        found,
        Err(Error::RuntimeError(RuntimeError::BacktrackLimitExceeded))
    )
}

fn build(expression: &str, match_case: bool, backtrack_limit: usize) -> Result<Regex, SearchError> {
    RegexBuilder::new(expression)
        .case_insensitive(!match_case)
        .multi_line(true)
        .allow_input_assertion_overrides(true)
        .backtrack_limit(backtrack_limit)
        .max_prog_size(LARGEST_PROGRAM)
        .build()
        .map_err(|error| compile_error(&error))
}

fn compile_error(error: &Error) -> SearchError {
    let Error::CompileError(error) = error else {
        return SearchError::InvalidPattern;
    };
    match error.as_ref() {
        CompileError::PatternTooComplex => SearchError::TooComplex,
        CompileError::InnerError(inner) if inner.size_limit().is_some() => SearchError::TooComplex,
        _ => SearchError::InvalidPattern,
    }
}
