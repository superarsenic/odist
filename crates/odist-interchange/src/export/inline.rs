use crate::link::is_external;
use odist_core::{
    CharacterStyleRef, InlineObject, LINE_BREAK, Look, Marks, Node, StyleSheet, written_tags,
};
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;

const NESTED_LOOKS: [Look; 6] = [
    Look::BOLD,
    Look::ITALIC,
    Look::UNDERLINE,
    Look::STRIKETHROUGH,
    Look::SUPERSCRIPT,
    Look::SUBSCRIPT,
];
const INLINE_SYNTAX: &str = "\\`*_[]<>&~|";
const UNSAFE_IN_ADDRESSES: &str = " ()<>\\|";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineEnd {
    HardBreak,
    Tag,
    Space,
}

impl LineEnd {
    const fn text(self) -> &'static str {
        match self {
            Self::HardBreak => "\\\n",
            Self::Tag => "<br>",
            Self::Space => " ",
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Written {
    look: Look,
    is_code: bool,
    link: Option<Arc<str>>,
    object: Option<Arc<InlineObject>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineStart {
    Blank,
    Digits,
    Other,
}

#[derive(Clone, Default)]
pub struct Letters {
    text: Vec<char>,
    run_of: Vec<usize>,
    runs: Vec<Written>,
    tags: Vec<bool>,
}

impl Letters {
    pub fn plain(text: &str, look: Look) -> Self {
        let text: Vec<char> = text.chars().collect();
        Self {
            run_of: vec![0; text.len()],
            tags: Vec::new(),
            runs: vec![Written {
                look,
                ..Written::default()
            }],
            text,
        }
    }

    pub fn of(node: &Node, sheet: &StyleSheet, with_tags: bool) -> Self {
        let Some(text) = node.text() else {
            return Self::default();
        };
        let lengths = text.runs().iter().map(|run| run.length as usize);
        let spread = lengths.enumerate();
        let mut letters = Self {
            tags: Vec::new(),
            text: text.as_str().chars().collect(),
            run_of: spread
                .flat_map(|(index, length)| std::iter::repeat_n(index, length))
                .collect(),
            runs: text
                .runs()
                .iter()
                .map(|run| written(&run.marks, sheet))
                .collect(),
        };
        if with_tags {
            letters.tags = vec![false; letters.text.len()];
            for tag in written_tags(text) {
                letters.keep_tag(tag.from.0 as usize..tag.to.0 as usize);
            }
        }
        letters
    }

    fn keep_tag(&mut self, tag: Range<usize>) {
        let runs = self.run_of.get(tag.clone()).unwrap_or_default().iter();
        let mut looks = runs
            .filter_map(|run| self.runs.get(*run))
            .map(|run| (run.look, run.is_code, &run.link));
        let first = looks.next();
        if first.is_some_and(|first| !first.1 && looks.all(|look| look == first))
            && let Some(letters) = self.tags.get_mut(tag)
        {
            letters.fill(true);
        }
    }

    fn is_in_tag(&self, index: usize) -> bool {
        self.tags.get(index).copied().unwrap_or(false)
    }

    fn is_inside_a_word(&self, index: usize) -> bool {
        let is_joined = |letter: Option<&char>| letter.is_some_and(|one| one.is_alphanumeric());
        let (before, after) = self.text.split_at(index.min(self.text.len()));
        is_joined(before.iter().rev().find(|letter| **letter != '_'))
            && is_joined(after.iter().find(|letter| **letter != '_'))
    }

    fn line_starts(&self) -> Vec<LineStart> {
        let mut state = LineStart::Blank;
        let mut starts = Vec::with_capacity(self.text.len());
        for letter in &self.text {
            starts.push(state);
            state = match (state, letter) {
                (_, &LINE_BREAK) => LineStart::Blank,
                (LineStart::Blank, letter) if is_blank(*letter) => LineStart::Blank,
                (LineStart::Blank | LineStart::Digits, '0'..='9') => LineStart::Digits,
                _ => LineStart::Other,
            };
        }
        starts
    }
}

fn written(marks: &Marks, sheet: &StyleSheet) -> Written {
    let characters = &sheet.styles().characters;
    let known = marks.style.filter(|style| characters.contains(*style));
    let base = known.and_then(|style| characters.built_in_base(style));
    let own = match base {
        Some(CharacterStyleRef::Emphasis) => Look::ITALIC,
        Some(CharacterStyleRef::Strong) => Look::BOLD,
        _ => Look::default(),
    };
    Written {
        look: sheet.resolved().shown(marks).look | own,
        is_code: base == Some(CharacterStyleRef::Code),
        link: marks.link.clone().filter(|link| is_external(link)),
        object: marks.object.clone(),
    }
}

pub fn render(
    letters: &Letters,
    line_end: LineEnd,
    object_text: &dyn Fn(&InlineObject) -> String,
) -> String {
    let mut writer = Writer {
        letters,
        line_starts: letters.line_starts(),
        trailing_hashes: letters.text.len()
            - letters
                .text
                .iter()
                .rev()
                .take_while(|letter| **letter == '#' || is_blank(**letter))
                .count(),
        line_end,
        object_text,
        out: String::new(),
        closed_at: 0,
    };
    let (start, end) = writer.trimmed(0, letters.text.len(), is_blank);
    writer.render_links(start, end);
    writer.out
}

struct Writer<'a> {
    letters: &'a Letters,
    line_starts: Vec<LineStart>,
    trailing_hashes: usize,
    line_end: LineEnd,
    object_text: &'a dyn Fn(&InlineObject) -> String,
    out: String,
    closed_at: usize,
}

impl Writer<'_> {
    fn trimmed(&self, start: usize, end: usize, is_gap: fn(char) -> bool) -> (usize, usize) {
        let covered = self.letters.text.get(start..end).unwrap_or_default();
        let before = covered.iter().take_while(|letter| is_gap(**letter)).count();
        let rest = covered.iter().rev().take(covered.len() - before);
        let after = rest.take_while(|letter| is_gap(**letter)).count();
        (start + before, end - after)
    }

    fn letter(&self, index: usize) -> Option<char> {
        self.letters.text.get(index).copied()
    }

    fn marks(&self, index: usize) -> Option<&Written> {
        self.letters.runs.get(*self.letters.run_of.get(index)?)
    }

    fn end_of_same<T: PartialEq>(
        &self,
        from: usize,
        end: usize,
        value: impl Fn(Option<&Written>) -> T,
    ) -> usize {
        let first = value(self.marks(from));
        let same = (from + 1..end).take_while(|index| value(self.marks(*index)) == first);
        from + 1 + same.count()
    }

    fn render_links(&mut self, start: usize, end: usize) {
        let mut from = start;
        while from < end {
            let link_of = |marks: Option<&Written>| marks.and_then(|marks| marks.link.clone());
            let link = link_of(self.marks(from));
            let to = self.end_of_same(from, end, link_of);
            if let Some(link) = link {
                self.open_bracket();
                self.render_span(from, to, 0);
                self.out.push_str("](");
                self.out.push_str(&address(&link));
                self.out.push(')');
            } else {
                self.render_span(from, to, 0);
            }
            from = to;
        }
    }

    fn open_bracket(&mut self) {
        if self.out.ends_with('!') {
            self.out.pop();
            self.out.push_str("\\!");
        }
        self.out.push('[');
    }

    fn render_span(&mut self, start: usize, end: usize, depth: usize) {
        let Some(look) = NESTED_LOOKS.get(depth).copied() else {
            self.render_letters(start, end);
            return;
        };
        let mut from = start;
        while from < end {
            let has_look = |marks: Option<&Written>| marks.is_some_and(|m| m.look.contains(look));
            let to = self.end_of_same(from, end, has_look);
            if has_look(self.marks(from)) {
                self.render_marked(from, to, depth, look);
            } else {
                self.render_span(from, to, depth + 1);
            }
            from = to;
        }
    }

    fn render_marked(&mut self, from: usize, to: usize, depth: usize, look: Look) {
        let (inner, inner_end) = self.trimmed(from, to, is_gap_beside_marks);
        self.render_span(from, inner, depth + 1);
        if inner < inner_end {
            let before = std::mem::take(&mut self.out);
            self.render_span(inner, inner_end, depth + 1);
            let content = std::mem::replace(&mut self.out, before);
            let (open, close) = self.delimiters(look, inner, inner_end, &content);
            for part in [open, &content, close] {
                self.out.push_str(part);
            }
            self.closed_at = self.out.len();
        }
        self.render_span(inner_end, to, depth + 1);
    }

    fn delimiters(
        &self,
        look: Look,
        from: usize,
        to: usize,
        content: &str,
    ) -> (&'static str, &'static str) {
        let is_readable = self.opens_before(content) && self.closes_after(content, to);
        let before = from.checked_sub(1).and_then(|index| self.letter(index));
        let mut beside = [before, self.letter(to)].into_iter().flatten();
        let is_inside_a_word = beside.any(is_word_character);
        let ends_in_a_tag = to
            .checked_sub(1)
            .is_some_and(|last| self.letters.is_in_tag(last));
        match look {
            Look::BOLD if is_readable => ("**", "**"),
            Look::BOLD => ("<strong>", "</strong>"),
            Look::ITALIC if is_readable && (is_inside_a_word || ends_in_a_tag) => ("*", "*"),
            Look::ITALIC if is_readable => ("_", "_"),
            Look::ITALIC => ("<em>", "</em>"),
            Look::STRIKETHROUGH if is_readable && !is_inside_a_word => ("~~", "~~"),
            Look::STRIKETHROUGH => ("<del>", "</del>"),
            Look::SUPERSCRIPT => ("<sup>", "</sup>"),
            Look::SUBSCRIPT => ("<sub>", "</sub>"),
            _ => ("<u>", "</u>"),
        }
    }

    fn opens_before(&self, content: &str) -> bool {
        let is_beside_closed = !self.out.is_empty() && self.closed_at == self.out.len();
        let is_after_a_word = self.out.chars().next_back().is_some_and(joins_words);
        let starts_oddly = content.chars().next().is_some_and(may_be_punctuation);
        !is_beside_closed && !(is_after_a_word && starts_oddly)
    }

    fn closes_after(&self, content: &str, to: usize) -> bool {
        let is_before_a_word = self.letter(to).is_some_and(joins_words);
        let ends_oddly = content.chars().next_back().is_some_and(may_be_punctuation);
        !(is_before_a_word && ends_oddly)
    }

    fn render_letters(&mut self, start: usize, end: usize) {
        let mut index = start;
        while index < end {
            let code = (index..end).take_while(|index| self.is_code(*index));
            let length = code.count();
            if length == 0 {
                self.render_letter(index);
                index += 1;
                continue;
            }
            let covered = self.letters.text.get(index..index + length);
            let code = code_markdown(covered.unwrap_or_default(), self.line_end == LineEnd::Tag);
            self.out.push_str(&code);
            index += length;
        }
    }

    fn is_code(&self, index: usize) -> bool {
        let is_marked = |marks: &Written| marks.is_code && marks.object.is_none();
        self.marks(index).is_some_and(is_marked) && self.letter(index) != Some(LINE_BREAK)
    }

    fn render_letter(&mut self, index: usize) {
        let Some(letter) = self.letter(index) else {
            return;
        };
        if let Some(object) = self.marks(index).and_then(|marks| marks.object.clone()) {
            let text = (self.object_text)(&object);
            if text.starts_with('[') {
                self.open_bracket();
                self.out.push_str(text.get(1..).unwrap_or_default());
            } else {
                self.out.push_str(&text);
            }
            return;
        }
        match letter {
            LINE_BREAK => self.out.push_str(self.line_end.text()),
            '\n' | '\r' => self.out.push(' '),
            _ => {
                if self.needs_escape(index, letter) {
                    self.out.push('\\');
                }
                self.out.push(letter);
            }
        }
    }

    fn needs_escape(&self, index: usize, letter: char) -> bool {
        if self.letters.is_in_tag(index) {
            return letter == '_' && !self.letters.is_inside_a_word(index);
        }
        let start = self.line_starts.get(index).copied();
        INLINE_SYNTAX.contains(letter)
            || match letter {
                '#' if self.line_end == LineEnd::Space && index >= self.trailing_hashes => true,
                '#' | '-' | '+' | '=' => start == Some(LineStart::Blank),
                '.' | ')' => start == Some(LineStart::Digits),
                '^' => self.out.ends_with('['),
                _ => false,
            }
    }
}

fn is_blank(letter: char) -> bool {
    matches!(letter, ' ' | '\t' | '\u{A0}' | LINE_BREAK)
}

fn is_gap_beside_marks(letter: char) -> bool {
    is_blank(letter) || letter.is_whitespace()
}

fn is_word_character(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || !letter.is_ascii()
}

fn joins_words(letter: char) -> bool {
    !is_blank(letter) && !letter.is_ascii_punctuation()
}

fn may_be_punctuation(letter: char) -> bool {
    letter.is_ascii_punctuation() || (!letter.is_ascii() && !letter.is_alphanumeric())
}

fn code_markdown(code: &[char], is_in_a_table: bool) -> String {
    let text: String = code.iter().collect();
    let longest = text.split(|letter| letter != '`').map(str::len).max();
    let fence = "`".repeat(longest.unwrap_or(0) + 1);
    let is_spaced = text.starts_with(' ')
        && text.ends_with(' ')
        && !code.iter().all(|letter| is_blank(*letter));
    let touches_the_fence = text.starts_with('`') || text.ends_with('`');
    let gap = if touches_the_fence || is_spaced {
        " "
    } else {
        ""
    };
    let text = text.replace(['\n', '\r'], " ");
    let text = if is_in_a_table {
        text.replace('|', "\\|")
    } else {
        text
    };
    [&fence, gap, &text, gap, &fence].concat()
}

fn address(link: &str) -> String {
    let mut out = String::with_capacity(link.len());
    for letter in link.chars() {
        if letter.is_ascii_control() || UNSAFE_IN_ADDRESSES.contains(letter) {
            let _ = write!(out, "%{:02X}", u32::from(letter));
        } else {
            out.push(letter);
        }
    }
    out
}
