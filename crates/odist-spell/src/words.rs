use crate::dictionaries::Script;
use icu_segmenter::options::WordBreakInvariantOptions;
use icu_segmenter::{WordSegmenter, WordSegmenterBorrowed};
use std::iter;
use std::ops::Range;

const LAST_LATIN: char = '\u{24F}';
const LATIN_ADDITIONS: std::ops::RangeInclusive<char> = '\u{1E00}'..='\u{1EFF}';
const CYRILLIC: std::ops::RangeInclusive<char> = '\u{400}'..='\u{52F}';
const HYPHENS: [&str; 2] = ["-", "\u{2010}"];

pub struct Words(WordSegmenterBorrowed<'static>);

#[derive(Debug, PartialEq, Eq)]
pub struct Compound<'a> {
    pub whole: &'a str,
    pub parts: Vec<Range<usize>>,
    pub has_dot_behind: bool,
}

impl Default for Words {
    fn default() -> Self {
        Self(WordSegmenter::new_auto(WordBreakInvariantOptions::default()))
    }
}

impl Words {
    pub fn in_text<'a>(&self, text: &'a str) -> Vec<Compound<'a>> {
        let mut found: Vec<Vec<Range<usize>>> = Vec::new();
        let (mut start, mut is_joined, mut is_after_word) = (0, false, false);
        for (end, kind) in self.0.segment_str(text).iter_with_word_type() {
            let part = text.get(start..end).unwrap_or_default();
            if kind.is_word_like() && !part.is_empty() {
                match found.last_mut().filter(|_| is_joined) {
                    Some(parts) => parts.push(start..end),
                    None => found.push(iter::once(start..end).collect()),
                }
                (is_joined, is_after_word) = (false, true);
            } else {
                is_joined = is_after_word && HYPHENS.contains(&part);
                is_after_word = false;
            }
            start = end;
        }
        let compounds = found.into_iter().filter_map(|parts| {
            let range = parts.first()?.start..parts.last()?.end;
            Some(Compound {
                whole: text.get(range.clone())?,
                has_dot_behind: text.get(range.end..)?.starts_with('.'),
                parts,
            })
        });
        compounds.collect()
    }
}

pub fn without_checks(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = None;
    let ends = text.char_indices().chain([(text.len(), ' ')]);
    for (at, letter) in ends {
        match (letter.is_whitespace(), start) {
            (false, None) => start = Some(at),
            (true, Some(from)) => {
                if text.get(from..at).is_some_and(is_no_prose) {
                    found.push(from..at);
                }
                start = None;
            }
            _ => {}
        }
    }
    found
}

fn is_no_prose(chunk: &str) -> bool {
    let inside = chunk.trim_matches(|letter: char| !letter.is_alphanumeric() && letter != '#');
    let is_tag = |chunk: &str| {
        let name = chunk.strip_prefix('#');
        name.and_then(|name| name.chars().next())
            .is_some_and(char::is_alphabetic)
    };
    let is_address = inside.contains("://") || inside.starts_with("www.");
    let is_mail = inside
        .split_once('@')
        .is_some_and(|(name, place)| !name.is_empty() && place.contains('.'));
    let is_shortcut = inside.split_once('+').is_some_and(|(key, _)| {
        let mut letters = key.chars();
        letters.next().is_some_and(char::is_uppercase) && letters.all(char::is_alphanumeric)
    });
    is_address || is_mail || is_shortcut || is_tag(inside) || inside.contains('\\')
}

pub fn is_checked(word: &str, script: Script) -> bool {
    let is_expected = |letter: char| match script {
        Script::Cyrillic => CYRILLIC.contains(&letter),
        Script::Latin => letter <= LAST_LATIN || LATIN_ADDITIONS.contains(&letter),
    };
    let mut letters = word.chars().filter(|letter| letter.is_alphabetic());
    let is_acronym = word.chars().filter(|letter| letter.is_alphabetic()).count() > 1
        && !word.chars().any(char::is_lowercase);
    word.chars().nth(1).is_some()
        && !is_acronym
        && letters.all(is_expected)
        && !word.chars().any(char::is_numeric)
        && !word.contains('_')
}
