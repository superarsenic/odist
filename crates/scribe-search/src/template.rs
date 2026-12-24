use crate::SearchError;
use fancy_regex::{Captures, Regex};
use scribe_core::LINE_BREAK;
use std::iter::Peekable;
use std::str::Chars;

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Literal(char),
    Group(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Template(Vec<Part>);

impl Template {
    pub fn literal(text: &str) -> Self {
        Self(text.chars().map(Part::Literal).collect())
    }

    pub fn parse(source: &str, regex: &Regex) -> Result<Self, SearchError> {
        let mut parts = Vec::new();
        let mut rest = source.chars().peekable();
        while let Some(c) = rest.next() {
            match c {
                '\\' => parts.extend(rest.next().map(Part::Literal)),
                '$' => parts.push(Part::Group(group(&mut rest, regex)?)),
                _ => parts.push(Part::Literal(c)),
            }
        }
        Ok(Self(parts))
    }

    pub fn expand(&self, captures: &Captures<'_, str>) -> String {
        let mut text = String::new();
        for part in &self.0 {
            match part {
                Part::Literal(c) => text.push(*c),
                Part::Group(number) => {
                    text.push_str(captures.get(*number).map_or("", |group| group.as_str()));
                }
            }
        }
        text.replace('\n', LINE_BREAK.encode_utf8(&mut [0; 4]))
    }
}

fn group(rest: &mut Peekable<Chars<'_>>, regex: &Regex) -> Result<usize, SearchError> {
    let found = if rest.next_if_eq(&'{').is_some() {
        named_group(rest, regex)
    } else {
        numbered_group(rest, regex.captures_len())
    };
    found.ok_or(SearchError::InvalidReplacement)
}

fn named_group(rest: &mut Peekable<Chars<'_>>, regex: &Regex) -> Option<usize> {
    let mut name = String::new();
    loop {
        match rest.next()? {
            '}' => break,
            c => name.push(c),
        }
    }
    regex
        .capture_names()
        .position(|known| known == Some(name.as_str()))
}

fn numbered_group(rest: &mut Peekable<Chars<'_>>, groups: usize) -> Option<usize> {
    let mut number = None;
    while let Some(digit) = rest.peek().and_then(|c| c.to_digit(10)) {
        let longer = number.unwrap_or(0) * 10 + digit as usize;
        if longer >= groups {
            break;
        }
        number = Some(longer);
        rest.next();
    }
    number
}

#[cfg(test)]
mod tests {
    use super::Template;
    use crate::SearchError;
    use fancy_regex::Regex;

    fn expanded(source: &str) -> Result<String, SearchError> {
        let regex = Regex::new(r"(?<first>\w)(\w)(x)?").unwrap();
        let captures = regex.captures("ab").unwrap().unwrap();
        Template::parse(source, &regex).map(|template| template.expand(&captures))
    }

    #[test]
    fn groups_are_numbered_or_named() {
        assert_eq!(expanded("$2-$1-$0").as_deref(), Ok("b-a-ab"));
        assert_eq!(expanded("${first}!").as_deref(), Ok("a!"));
    }

    #[test]
    fn digits_that_name_no_group_are_text() {
        assert_eq!(expanded("$10").as_deref(), Ok("a0"));
    }

    #[test]
    fn a_group_that_took_no_part_is_empty() {
        assert_eq!(expanded("[$3]").as_deref(), Ok("[]"));
    }

    #[test]
    fn a_backslash_makes_the_next_character_literal() {
        assert_eq!(expanded(r"\$1\\\n").as_deref(), Ok(r"$1\n"));
    }

    #[test]
    fn unknown_groups_are_refused() {
        for source in ["$7", "$", "$x", "${last}", "${first"] {
            assert_eq!(expanded(source), Err(SearchError::InvalidReplacement));
        }
    }
}
