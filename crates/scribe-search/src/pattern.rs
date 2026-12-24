use crate::SearchError;
use crate::expression::{PARAGRAPH_LINE_BREAK, literal, translated};
use crate::template::Template;
use fancy_regex::{CompileError, Error, Regex, RegexBuilder};
use scribe_core::{CharOffset, LINE_BREAK};
use std::borrow::Cow;
use std::time::{Duration, Instant};

const TIME_LIMIT_PER_PARAGRAPH: Duration = Duration::from_millis(500);
const BACKTRACK_LIMIT: usize = 1_000_000;
const LARGEST_PROGRAM: usize = 50_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub match_case: bool,
    pub whole_word: bool,
    pub regular_expression: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CharRange {
    pub start: CharOffset,
    pub end: CharOffset,
}

impl CharRange {
    pub const fn new(start: u32, end: u32) -> Self {
        Self {
            start: CharOffset(start),
            end: CharOffset(end),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    pub range: CharRange,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Pattern {
    regex: Regex,
    options: Options,
}

impl Pattern {
    pub fn compile(source: &str, options: Options) -> Result<Self, SearchError> {
        if source.is_empty() {
            return Err(SearchError::InvalidPattern);
        }
        let expression = if options.regular_expression {
            translated(source)
        } else {
            literal(source)
        };
        let mut regex = build(&expression, options)?;
        if options.whole_word {
            regex = build(&format!(r"(?<!\w)(?:{expression})(?!\w)"), options)?;
        }
        Ok(Self { regex, options })
    }

    pub fn options(&self) -> Options {
        self.options
    }

    pub fn find(&self, text: &str) -> Result<Vec<CharRange>, SearchError> {
        let searched = searchable(text);
        let watch = Stopwatch::start();
        let mut offsets = CharCounter::new(&searched);
        self.regex
            .find_iter(searched.as_ref())
            .map(|found| {
                let found = found.map_err(|_| SearchError::TooComplex)?;
                watch.check()?;
                Ok(offsets.range(found.start(), found.end()))
            })
            .collect()
    }

    pub fn replace(&self, text: &str, replacement: &str) -> Result<Vec<Replacement>, SearchError> {
        let searched = searchable(text);
        let watch = Stopwatch::start();
        let mut offsets = CharCounter::new(&searched);
        let template = if self.options.regular_expression {
            Template::parse(replacement, &self.regex)
        } else {
            Ok(Template::literal(replacement))
        };
        self.regex
            .captures_iter(searched.as_ref())
            .map(|captures| {
                let captures = captures.map_err(|_| SearchError::TooComplex)?;
                watch.check()?;
                let whole = captures.get(0).ok_or(SearchError::InvalidPattern)?;
                Ok(Replacement {
                    range: offsets.range(whole.start(), whole.end()),
                    text: template.as_ref().map_err(|error| *error)?.expand(&captures),
                })
            })
            .collect()
    }
}

fn build(expression: &str, options: Options) -> Result<Regex, SearchError> {
    RegexBuilder::new(expression)
        .case_insensitive(!options.match_case)
        .multi_line(true)
        .backtrack_limit(BACKTRACK_LIMIT)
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

fn searchable(text: &str) -> Cow<'_, str> {
    if text.contains(LINE_BREAK) {
        Cow::Owned(text.replace(LINE_BREAK, PARAGRAPH_LINE_BREAK.encode_utf8(&mut [0; 4])))
    } else {
        Cow::Borrowed(text)
    }
}

struct Stopwatch(Instant);

impl Stopwatch {
    fn start() -> Self {
        Self(Instant::now())
    }

    fn check(&self) -> Result<(), SearchError> {
        if self.0.elapsed() > TIME_LIMIT_PER_PARAGRAPH {
            Err(SearchError::TooComplex)
        } else {
            Ok(())
        }
    }
}

struct CharCounter<'t> {
    text: &'t str,
    byte: usize,
    count: u32,
}

impl<'t> CharCounter<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            text,
            byte: 0,
            count: 0,
        }
    }

    fn range(&mut self, start: usize, end: usize) -> CharRange {
        CharRange::new(self.at(start), self.at(end))
    }

    fn at(&mut self, byte: usize) -> u32 {
        if byte < self.byte {
            self.byte = 0;
            self.count = 0;
        }
        let passed = self.text.get(self.byte..byte).unwrap_or_default();
        self.count += u32::try_from(passed.chars().count()).unwrap_or(u32::MAX);
        self.byte = byte;
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::{CharRange, Options, Pattern};
    use crate::SearchError;
    use std::time::{Duration, Instant};

    const PLAIN: Options = Options {
        match_case: false,
        whole_word: false,
        regular_expression: false,
    };
    const REGEX: Options = Options {
        regular_expression: true,
        ..PLAIN
    };
    const WORD: Options = Options {
        whole_word: true,
        ..PLAIN
    };

    fn found(source: &str, text: &str, options: Options) -> Vec<(u32, u32)> {
        Pattern::compile(source, options)
            .unwrap()
            .find(text)
            .unwrap()
            .into_iter()
            .map(|range| (range.start.0, range.end.0))
            .collect()
    }

    fn matched(source: &str, text: &str) -> Vec<String> {
        found(source, text, REGEX)
            .into_iter()
            .map(|(start, end)| {
                text.chars()
                    .skip(start as usize)
                    .take((end - start) as usize)
                    .collect()
            })
            .collect()
    }

    fn replaced(source: &str, text: &str, replacement: &str, options: Options) -> String {
        let pattern = Pattern::compile(source, options).unwrap();
        let mut result: Vec<char> = text.chars().collect();
        for change in pattern.replace(text, replacement).unwrap().iter().rev() {
            let CharRange { start, end } = change.range;
            result.splice(start.0 as usize..end.0 as usize, change.text.chars());
        }
        result.into_iter().collect()
    }

    #[test]
    fn plain_searches_take_punctuation_literally_and_ignore_case_unless_asked() {
        let exact = Options {
            match_case: true,
            ..PLAIN
        };
        assert_eq!(found("a.b", "a.b axb A.B", PLAIN), [(0, 3), (8, 11)]);
        assert_eq!(found("a.b", "a.b axb A.B", exact), [(0, 3)]);
        assert_eq!(found(r"(\E[", r"x(\E[y", PLAIN), [(1, 5)]);
        assert_eq!(found("ЁЖ", "ёж и ЁЖ", PLAIN), [(0, 2), (5, 7)]);
        assert_eq!(found("<b>", "a <b> c", PLAIN), [(2, 5)]);
    }

    #[test]
    fn match_offsets_count_code_points() {
        assert_eq!(found("x", "👍x👍👍x", PLAIN), [(1, 2), (4, 5)]);
    }

    #[test]
    fn whole_word_searches_skip_parts_of_words() {
        let expression = Options {
            regular_expression: true,
            ..WORD
        };
        assert_eq!(
            found("cat", "cat concat cats (cat)", WORD),
            [(0, 3), (17, 20)]
        );
        assert_eq!(found("дом", "домик дом", WORD), [(6, 9)]);
        assert_eq!(found("cat|dog", "cats dog", expression), [(5, 8)]);
    }

    #[test]
    fn regular_expressions_support_groups_anchors_and_references() {
        assert_eq!(
            found(r"^\w+", "one two\u{2028}three", REGEX),
            [(0, 3), (8, 13)]
        );
        assert_eq!(
            replaced(r"(\w+) (\w+)", "👍 hello world, big sky", "$2 $1", REGEX),
            "👍 world hello, sky big"
        );
        assert_eq!(replaced("^", "item", "- ", REGEX), "- item");
        assert_eq!(replaced("a", "banana", "$1", PLAIN), "b$1n$1n$1");
        assert_eq!(replaced(" ", "a b", "\n", PLAIN), "a\u{2028}b");
    }

    #[test]
    fn line_breaks_end_lines_and_come_back_from_groups() {
        assert_eq!(matched(".+", "one\u{2028}two"), ["one", "two"]);
        assert_eq!(found("$", "ab\u{2028}c", REGEX), [(2, 2), (4, 4)]);
        assert_eq!(found(r"\n", "a\u{2028}b", REGEX), [(1, 2)]);
        assert_eq!(found("\u{2028}", "a\u{2028}b", PLAIN), [(1, 2)]);
        assert_eq!(
            replaced(r"(?s)(.+)", "a\u{2028}b", "<$1>", REGEX),
            "<a\u{2028}b>"
        );
    }

    #[test]
    fn bad_patterns_and_replacements_are_reported() {
        let expression_of_words = Options {
            regular_expression: true,
            ..WORD
        };
        let refused = |source, options| Pattern::compile(source, options).err();
        assert_eq!(refused("", PLAIN), Some(SearchError::InvalidPattern));
        assert_eq!(refused("(", REGEX), Some(SearchError::InvalidPattern));
        assert_eq!(
            refused("a)(b", expression_of_words),
            Some(SearchError::InvalidPattern)
        );
        let letter = Pattern::compile("a", REGEX).unwrap();
        assert_eq!(
            letter.replace("a", "$7"),
            Err(SearchError::InvalidReplacement)
        );
        assert_eq!(letter.replace("b", "$7"), Ok(Vec::new()));
    }

    #[test]
    fn nested_repeats_without_references_need_no_backtracking() {
        assert_eq!(found("(a+)+b", &"a".repeat(40), REGEX), []);
    }

    #[test]
    fn patterns_that_take_forever_are_given_up() {
        let started = Instant::now();
        let endless = Pattern::compile(r"(a+)+\1b", REGEX).unwrap();
        assert_eq!(endless.find(&"a".repeat(40)), Err(SearchError::TooComplex));
        assert_eq!(
            endless.replace(&"a".repeat(40), ""),
            Err(SearchError::TooComplex)
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    fn doubling_calls(levels: usize) -> String {
        let calls: String = (0..levels)
            .map(|level| format!(r"(?<g{level}>\g<g{0}>x\g<g{0}>)?", level + 1))
            .collect();
        format!(r"{calls}(?<g{levels}>(?<a>a)\k<a>)")
    }

    #[test]
    fn patterns_that_grow_without_end_are_refused() {
        for source in ["(a{1000}){1000}", &doubling_calls(18)] {
            let started = Instant::now();
            let refused = Pattern::compile(source, REGEX).err();
            assert_eq!(refused, Some(SearchError::TooComplex), "{source}");
            assert!(started.elapsed() < Duration::from_secs(5));
        }
    }

    #[test]
    fn expressions_that_mean_the_same_as_in_the_cpp_version() {
        let cases: &[(&str, &str, &[&str])] = &[
            (r"\h+", "a \t\u{A0}fade", &[" \t\u{A0}"]),
            (r"\H+", "a b", &["a", "b"]),
            (r"[\h,]+", "a, b", &[", "]),
            (r"\v", "a\u{2028}b", &["\u{2028}"]),
            (r"\R", "a\u{2028}b", &["\u{2028}"]),
            (r"\u2028", "a\u{2028}b", &["\u{2028}"]),
            (r"\Qa.b\E.", "axb a.bc", &["a.bc"]),
            (r"\<b\>", "a <b>", &["<b>"]),
            (r"\u0041|\x{42}", "AB", &["A", "B"]),
            (r"\p{Script=Cyrillic}+", "да a", &["да"]),
            (r"[[a-z]&&[^aeiou]]+", "abcd", &["bcd"]),
            (r"[[a-z]--[aeiou]]+", "abcd", &["bcd"]),
            (r"(?<q>['x]).\k<q>", "'a'", &["'a'"]),
            (r"(a)\1", "aA", &["aA"]),
            (r"(?>a+)b|c++", "aabcc", &["aab", "cc"]),
            (r"(?<=a{1,3})b", "aab", &["b"]),
            (r"\bdon\b", "don't", &["don"]),
        ];
        for (source, text, expected) in cases {
            assert_eq!(&matched(source, text), expected, "{source}");
        }
    }

    #[test]
    fn expressions_that_differ_from_the_cpp_version() {
        assert_eq!(matched("ss", "ß"), [""; 0]);
        assert_eq!(matched("a*", "baac"), ["", "aa", ""]);
        assert_eq!(matched("[[:alpha:]]+", "да ab"), ["ab"]);
        assert_eq!(matched("[[a-z]-[aeiou]]+", "abc"), ["abc"]);
        assert_eq!(matched(r"\N{DIGIT ONE}", "1"), [""; 0]);
        assert_eq!(matched("a{,2}b{", "aab{"), ["aab{"]);
        for source in [
            r"\X",
            r"\cA",
            r"\0101",
            "(?w)a",
            r"\p{InCyrillic}",
            r"\p{Block=Cyrillic}",
        ] {
            assert_eq!(
                Pattern::compile(source, REGEX).err(),
                Some(SearchError::InvalidPattern),
                "{source}"
            );
        }
    }
}
