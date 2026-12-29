use super::contents::Listed;
use super::goal::Goal;
use super::markdown::MarkdownChoices;
use crate::link::is_external;
use odist_core::{
    CharacterStyleRef, InlineObject, LINE_BREAK, Look, Marks, Node, StyleSheet, written_tags,
};
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;

const NESTED: [Nested; 7] = [
    Nested::Highlight,
    Nested::Look(Look::BOLD),
    Nested::Look(Look::ITALIC),
    Nested::Look(Look::UNDERLINE),
    Nested::Look(Look::STRIKETHROUGH),
    Nested::Look(Look::SUPERSCRIPT),
    Nested::Look(Look::SUBSCRIPT),
];
const INLINE_SYNTAX: &str = "\\`*_[]<>&~|";
const NOT_IN_WIKI_LABELS: &str = "\\`*_[]<>~|$";
const PAIRS_NOT_IN_WIKI_LABELS: [&str; 2] = ["==", "%%"];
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

#[derive(Clone, Copy)]
pub struct Writing {
    pub line_end: LineEnd,
    pub is_in_a_table: bool,
    pub for_obsidian: bool,
}

#[derive(Clone, Copy)]
enum Nested {
    Highlight,
    Look(Look),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Link {
    Web(Arc<str>),
    Chapter(Arc<Goal>),
}

#[derive(Clone, Debug, Default)]
struct Written {
    look: Look,
    is_code: bool,
    is_highlighted: bool,
    link: Option<Link>,
    object: Option<Arc<InlineObject>>,
}

impl Written {
    fn shows(&self, nested: Nested) -> bool {
        match nested {
            Nested::Highlight => self.is_highlighted,
            Nested::Look(look) => self.look.contains(look),
        }
    }

    fn look_of_text(&self) -> (Look, bool, bool) {
        (self.look, self.is_code, self.is_highlighted)
    }

    fn is_footnote(&self) -> bool {
        let object = self.object.as_ref();
        object.is_some_and(|object| object.footnote().is_some())
    }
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

    pub fn leading_to(mut self, goal: &Arc<Goal>) -> Self {
        for run in &mut self.runs {
            run.link = Some(Link::Chapter(Arc::clone(goal)));
        }
        self
    }

    pub fn of(node: &Node, sheet: &StyleSheet, listed: &Listed, choices: MarkdownChoices) -> Self {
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
                .map(|run| written(&run.marks, sheet, listed, choices.for_obsidian))
                .collect(),
        };
        if choices.with_tags {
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
            .map(|run| (run.look_of_text(), &run.link));
        let first = looks.next();
        if first.is_some_and(|first| !first.0.1 && looks.all(|look| look == first))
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

fn written(marks: &Marks, sheet: &StyleSheet, listed: &Listed, for_obsidian: bool) -> Written {
    let characters = &sheet.styles().characters;
    let known = marks.style.filter(|style| characters.contains(*style));
    let base = known.and_then(|style| characters.built_in_base(style));
    let own = match base {
        Some(CharacterStyleRef::Emphasis) => Look::ITALIC,
        Some(CharacterStyleRef::Strong) => Look::BOLD,
        _ => Look::default(),
    };
    let shown = sheet.resolved().shown(marks);
    let link = marks.link.as_ref().and_then(|address| {
        if is_external(address) {
            return Some(Link::Web(Arc::clone(address)));
        }
        listed.links.get(address).cloned().map(Link::Chapter)
    });
    Written {
        look: shown.look | own,
        is_highlighted: for_obsidian && shown.highlight.is_some(),
        is_code: base == Some(CharacterStyleRef::Code),
        link,
        object: marks.object.clone(),
    }
}

pub fn render(
    letters: &Letters,
    writing: Writing,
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
        writing,
        object_text,
        wiki_target: None,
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
    writing: Writing,
    object_text: &'a dyn Fn(&InlineObject) -> String,
    wiki_target: Option<String>,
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
            match link {
                Some(link) if self.writing.for_obsidian => {
                    self.render_link_for_obsidian(from, to, &link);
                }
                Some(Link::Web(link)) => self.render_link(from, to, &address(&link)),
                Some(Link::Chapter(goal)) => self.render_link(from, to, &goal.address()),
                None => self.render_span(from, to, 0),
            }
            from = to;
        }
    }

    fn render_link(&mut self, from: usize, to: usize, address: &str) {
        self.open_bracket();
        self.render_span(from, to, 0);
        self.out.push_str("](");
        self.out.push_str(address);
        self.out.push(')');
    }

    fn render_link_for_obsidian(&mut self, from: usize, to: usize, link: &Link) {
        let is_footnote = |index: &usize| self.marks(*index).is_some_and(Written::is_footnote);
        let label = from + (from..to).take_while(is_footnote).count();
        self.render_span(from, label, 0);
        if label == to {
            return;
        }
        let goal = match link {
            Link::Web(link) => return self.render_link(label, to, &address(link)),
            Link::Chapter(goal) => goal,
        };
        let (inner, inner_end) = self.trimmed(label, to, is_gap_beside_marks);
        let Some(target) = self.wiki_target(inner, inner_end, goal) else {
            return self.render_link(label, to, &goal.encoded_address());
        };
        self.render_span(label, inner, 0);
        self.wiki_target = Some(target);
        self.render_span(inner, inner_end, 0);
        self.render_span(inner_end, to, 0);
    }

    fn wiki_target(&self, from: usize, to: usize, goal: &Goal) -> Option<String> {
        let look = self.marks(from).map(Written::look_of_text)?;
        let is_plain = |index| {
            self.marks(index).is_some_and(|marks| {
                marks.object.is_none() && !marks.is_code && marks.look_of_text() == look
            })
        };
        if from >= to || !(from..to).all(is_plain) {
            return None;
        }
        let label: String = self.letters.text.get(from..to)?.iter().collect();
        let target = goal.wiki_target()?;
        (label == target || may_label_a_wiki_link(&label)).then_some(target)
    }

    fn render_wiki_link(&mut self, start: usize, end: usize, target: &str) {
        let label = self.letters.text.get(start..end).unwrap_or_default();
        let label: String = label.iter().collect();
        self.open_bracket();
        self.out.push('[');
        self.out.push_str(target);
        if label != target {
            let bar = if self.writing.is_in_a_table {
                "\\|"
            } else {
                "|"
            };
            self.out.push_str(bar);
            self.out.push_str(&label);
        }
        self.out.push_str("]]");
    }

    fn open_bracket(&mut self) {
        if self.out.ends_with('!') {
            self.out.pop();
            self.out.push_str("\\!");
        }
        self.out.push('[');
    }

    fn render_span(&mut self, start: usize, end: usize, depth: usize) {
        let Some(nested) = NESTED.get(depth).copied() else {
            match self.wiki_target.take_if(|_| start < end) {
                Some(target) => self.render_wiki_link(start, end, &target),
                None => self.render_letters(start, end),
            }
            return;
        };
        let mut from = start;
        while from < end {
            let has_look = |marks: Option<&Written>| marks.is_some_and(|marks| marks.shows(nested));
            let to = self.end_of_same(from, end, has_look);
            if has_look(self.marks(from)) {
                self.render_marked(from, to, depth, nested);
            } else {
                self.render_span(from, to, depth + 1);
            }
            from = to;
        }
    }

    fn render_marked(&mut self, from: usize, to: usize, depth: usize, nested: Nested) {
        let (inner, inner_end) = self.trimmed(from, to, is_gap_beside_marks);
        self.render_span(from, inner, depth + 1);
        if inner < inner_end {
            let before = std::mem::take(&mut self.out);
            self.render_span(inner, inner_end, depth + 1);
            let content = std::mem::replace(&mut self.out, before);
            let (open, close) = self.delimiters(nested, inner, inner_end, &content);
            for part in [open, &content, close] {
                self.out.push_str(part);
            }
            self.closed_at = self.out.len();
        }
        self.render_span(inner_end, to, depth + 1);
    }

    fn delimiters(
        &self,
        nested: Nested,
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
        let look = match nested {
            Nested::Highlight if is_readable => return ("==", "=="),
            Nested::Highlight => return ("<mark>", "</mark>"),
            Nested::Look(look) => look,
        };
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
            let code = code_markdown(covered.unwrap_or_default(), self.writing.is_in_a_table);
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
            LINE_BREAK => self.out.push_str(self.writing.line_end.text()),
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
                '#' if self.writing.line_end == LineEnd::Space && index >= self.trailing_hashes => {
                    true
                }
                '#' | '-' | '+' | '=' => start == Some(LineStart::Blank),
                '.' | ')' => start == Some(LineStart::Digits),
                '^' => self.out.ends_with('['),
                _ => false,
            }
            || self.writing.for_obsidian && self.means_something_in_obsidian(index, letter)
    }

    fn means_something_in_obsidian(&self, index: usize, letter: char) -> bool {
        let before = index.checked_sub(1);
        let mut beside = [before, Some(index + 1)].into_iter().flatten();
        let is_highlighted = |index| self.marks(index).map(|marks| marks.is_highlighted);
        match letter {
            '$' => true,
            '%' => beside.any(|index| self.letter(index) == Some('%')),
            '=' => beside.any(|beside| {
                self.letter(beside) == Some('=')
                    || is_highlighted(beside).is_some_and(|one| Some(one) != is_highlighted(index))
            }),
            _ => false,
        }
    }
}

fn may_label_a_wiki_link(label: &str) -> bool {
    let mut entities = label.split('&').skip(1);
    let starts_an_entity = |rest: &str| {
        rest.chars()
            .next()
            .is_some_and(|letter| letter == '#' || letter.is_ascii_alphanumeric())
    };
    let is_unfit = |letter: char| letter.is_control() || NOT_IN_WIKI_LABELS.contains(letter);
    !label.contains(is_unfit)
        && !label.contains(LINE_BREAK)
        && !PAIRS_NOT_IN_WIKI_LABELS
            .iter()
            .any(|pair| label.contains(pair))
        && !entities.any(starts_an_entity)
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
