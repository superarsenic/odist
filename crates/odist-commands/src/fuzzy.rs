use std::cmp::Reverse;
use std::ops::Range;

const MATCH_SCORE: i64 = 1;
const WORD_START_BONUS: i64 = 8;
const CONSECUTIVE_BONUS: i64 = 5;
const FIRST_CHARACTER_BONUS: i64 = 4;
const MAX_GAP_PENALTY: usize = 3;
const LENGTH_PENALTY_DIVISOR: usize = 10;
const COMBINING_MARKS: std::ops::RangeInclusive<char> = '\u{300}'..='\u{36F}';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub score: i64,
    pub positions: Vec<usize>,
}

impl FuzzyMatch {
    pub fn of(pattern: &str, text: &str) -> Option<Self> {
        let text: Vec<char> = text.chars().collect();
        let pattern: Vec<char> = pattern
            .chars()
            .filter(|key| !key.is_whitespace())
            .map(folded)
            .collect();
        let mut found = Self::default();
        for (wanted, last) in pattern.iter().zip(last_places(&pattern, &text)?) {
            found.add(&text, *wanted, last);
        }
        let unmatched = text.len() - found.positions.len();
        found.score -= points(unmatched / LENGTH_PENALTY_DIVISOR);
        Some(found)
    }

    pub fn runs(&self) -> Vec<Range<usize>> {
        let mut runs: Vec<Range<usize>> = Vec::new();
        for position in &self.positions {
            match runs.last_mut() {
                Some(run) if run.end == *position => run.end += 1,
                _ => runs.push(*position..position + 1),
            }
        }
        runs
    }

    fn add(&mut self, text: &[char], wanted: char, last: usize) {
        let from = self.positions.last().map_or(0, |last| last + 1);
        let is_wanted = |index: &usize| folded(text[*index]) == wanted;
        let candidates = || (from..=last).filter(is_wanted);
        let is_consecutive = |index: usize| index == from && from > 0;
        let index = candidates()
            .find(|index| is_consecutive(*index) || is_word_start(text, *index))
            .or_else(|| candidates().next())
            .unwrap_or(last);
        self.score += MATCH_SCORE;
        if is_word_start(text, index) {
            self.score += WORD_START_BONUS;
        }
        if index == 0 {
            self.score += FIRST_CHARACTER_BONUS;
        }
        if is_consecutive(index) {
            self.score += CONSECUTIVE_BONUS;
        } else if from > 0 {
            self.score -= points((index - from).min(MAX_GAP_PENALTY));
        }
        self.positions.push(index);
    }
}

pub fn best_matches<T>(
    pattern: &str,
    items: impl IntoIterator<Item = T>,
    title: impl Fn(&T) -> &str,
) -> Vec<(T, FuzzyMatch)> {
    let mut matches: Vec<(T, FuzzyMatch)> = items
        .into_iter()
        .filter_map(|item| {
            let found = FuzzyMatch::of(pattern, title(&item))?;
            Some((item, found))
        })
        .collect();
    if !pattern.trim().is_empty() {
        matches.sort_by_key(|(item, found)| {
            let letters = title(item)
                .chars()
                .filter(|letter| letter.is_alphanumeric());
            let is_whole = letters.count() <= found.positions.len();
            (Reverse(found.score), !is_whole)
        });
    }
    matches
}

fn last_places(pattern: &[char], text: &[char]) -> Option<Vec<usize>> {
    let mut places = Vec::with_capacity(pattern.len());
    let mut end = text.len();
    for wanted in pattern.iter().rev() {
        end = text[..end]
            .iter()
            .rposition(|character| folded(*character) == *wanted)?;
        places.push(end);
    }
    places.reverse();
    Some(places)
}

fn points(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn folded(character: char) -> char {
    let mut upper = character.to_uppercase();
    let upper = match (upper.next(), upper.next()) {
        (Some(only), None) => only,
        _ => character,
    };
    upper.to_lowercase().next().unwrap_or(upper)
}

fn is_word_start(text: &[char], index: usize) -> bool {
    let Some(previous) = index.checked_sub(1).map(|before| text[before]) else {
        return true;
    };
    let is_in_word = previous.is_alphanumeric() || COMBINING_MARKS.contains(&previous);
    !is_in_word || previous.is_lowercase() && text[index].is_uppercase()
}
