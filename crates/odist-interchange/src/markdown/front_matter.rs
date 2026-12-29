use odist_core::{tag_key, tag_name};
use std::collections::HashSet;

const FENCE: &str = "---";
const OTHER_END: &str = "...";
const TAGS: &str = "tags";
const MOST_TAGS: usize = 1000;

#[derive(Default)]
pub struct FrontMatter<'a> {
    pub tags: Vec<&'a str>,
    pub rest: &'a str,
}

pub fn split(text: &str) -> FrontMatter<'_> {
    let rest = skipped(text);
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    let mut lines = text.get(..text.len() - rest.len()).unwrap_or_default();
    let mut is_in_tags = false;
    while let Some((line, after)) = line_of(lines) {
        lines = after;
        let field = line.split_once(':').filter(|_| names_a_field(line));
        if let Some((name, _)) = field {
            is_in_tags = name.eq_ignore_ascii_case(TAGS);
        }
        if !is_in_tags {
            continue;
        }
        let value = field.map_or(line, |(_, value)| value);
        let named = names_in(value).into_iter();
        tags.extend(named.filter(|name| seen.insert(tag_key(name))));
    }
    tags.truncate(MOST_TAGS);
    FrontMatter { tags, rest }
}

fn names_in(value: &str) -> Vec<&str> {
    let value = value.trim();
    let is_item = value.starts_with('-');
    let value = value.trim_start_matches(['-', ' ', '\t']);
    let value = value.split_once(" #").map_or(value, |(value, _)| value);
    let is_separator =
        |letter: char| matches!(letter, ',' | '[' | ']') || (!is_item && letter.is_whitespace());
    let names = value.split(is_separator).map(|name| {
        let name = name.trim().trim_matches(['"', '\'']);
        name.split_once('/').map_or(name, |(first, _)| first)
    });
    names.filter_map(tag_name).collect()
}

fn skipped(text: &str) -> &str {
    let Some((first, mut rest)) = line_of(text) else {
        return text;
    };
    if first != FENCE {
        return text;
    }
    let mut is_first = true;
    while let Some((line, after)) = line_of(rest) {
        if is_first && !names_a_field(line) {
            return text;
        }
        if line == FENCE || line == OTHER_END {
            return after;
        }
        is_first = false;
        rest = after;
    }
    text
}

fn line_of(text: &str) -> Option<(&str, &str)> {
    if text.is_empty() {
        return None;
    }
    let (line, rest) = text.split_once('\n').unwrap_or((text, ""));
    Some((line.trim_end_matches([' ', '\t', '\r']), rest))
}

fn names_a_field(line: &str) -> bool {
    line.split_once(':').is_some_and(|(name, _)| {
        name.starts_with(|letter: char| letter.is_ascii_alphabetic()) && !name.contains(' ')
    })
}
