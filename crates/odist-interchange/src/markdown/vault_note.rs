use super::front_matter;
use super::highlights::with_highlights;
use super::reader::Reader;
use super::{BYTE_ORDER_MARK, MAX_MARKDOWN_BYTES};
use crate::{ImportError, Picture};
use odist_core::{CharOffset, Document, Id, Text};
use pulldown_cmark::{Event, Options, Parser};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

pub const VAULT_SYNTAX: Options = Options::ENABLE_WIKILINKS.union(Options::ENABLE_MATH);

const COMMENT: &str = "%%";
const HTML_COMMENT: &str = "<!--";
const QUERIES: [&str; 8] = [
    "dataview",
    "dataviewjs",
    "query",
    "mermaid",
    "tasks",
    "base",
    "chart",
    "excalidraw",
];

pub trait Vault {
    fn picture(&mut self, address: &str) -> Option<Picture>;
    fn note(&mut self, address: &str) -> Option<Arc<str>>;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    pub comments: usize,
    pub formulas: usize,
    pub code: Vec<String>,
    pub properties: Vec<String>,
    pub tags: Vec<String>,
    pub links: Vec<String>,
    pub embeds: Vec<String>,
    pub files: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct VaultNote {
    pub document: Document,
    pub places: HashMap<String, Id>,
    pub left_out: LeftOut,
}

pub struct OpenVault<'a> {
    pub vault: &'a mut dyn Vault,
    pub joins_lines: bool,
    pub left_out: LeftOut,
    pub places: HashMap<String, Id>,
    pub widths: Vec<Option<u32>>,
    pub hides_text: bool,
    pub title: Range<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CalloutHead {
    pub kind: &'static str,
    pub title: Option<String>,
    pub length: usize,
}

pub fn from_vault_note(
    markdown: &[u8],
    vault: &mut dyn Vault,
    joins_lines: bool,
) -> Result<VaultNote, ImportError> {
    if markdown.len() > MAX_MARKDOWN_BYTES {
        return Err(ImportError::TooLarge);
    }
    let text = std::str::from_utf8(markdown).map_err(|_| ImportError::NotText)?;
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let front = front_matter::of_vault_note(text);
    let (text, comments) = without_comments(front.rest);
    let open = OpenVault {
        vault,
        joins_lines,
        left_out: LeftOut {
            comments,
            properties: owned(front.others),
            tags: owned(front.refused),
            ..LeftOut::default()
        },
        places: HashMap::new(),
        widths: Vec::new(),
        hides_text: false,
        title: 0..0,
    };
    let mut no_images = |_: &_| None;
    let mut reader = Reader::in_vault(&mut no_images, open);
    reader.read(&text, 0);
    reader.finish_note(&front.tags)
}

fn owned(names: Vec<&str>) -> Vec<String> {
    names.into_iter().map(str::to_owned).collect()
}

pub fn note_once(list: &mut Vec<String>, name: &str) {
    if !name.is_empty() && !list.iter().any(|known| known == name) {
        list.push(name.to_owned());
    }
}

impl LeftOut {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn note_code(&mut self, language: &str) {
        let language = language.split_whitespace().next().unwrap_or_default();
        if QUERIES
            .iter()
            .any(|query| query.eq_ignore_ascii_case(language))
        {
            note_once(&mut self.code, language);
        }
    }

    pub fn note_html(&mut self, html: &str) {
        self.comments += html.matches(HTML_COMMENT).count();
    }
}

fn without_comments(text: &str) -> (String, usize) {
    let mut kept = String::with_capacity(text.len());
    let mut count = 0;
    let mut fence: Option<&str> = None;
    let mut rest = text;
    let mut starts_a_line = true;
    while let Some(first) = rest.chars().next() {
        if starts_a_line {
            let line = rest.split_inclusive('\n').next().unwrap_or(rest);
            let marker = fence_of(line);
            let is_code = match (fence, marker) {
                (Some(open), Some(marker)) if closes(open, marker, line) => {
                    fence = None;
                    true
                }
                (Some(_), _) => true,
                (None, Some(_)) => {
                    fence = marker;
                    true
                }
                (None, None) => false,
            };
            if is_code {
                kept.push_str(line);
                rest = rest.get(line.len()..).unwrap_or_default();
                continue;
            }
        }
        let length = match first {
            '`' => code_length(rest),
            '\\' => first.len_utf8() + rest.chars().nth(1).map_or(0, char::len_utf8),
            _ => first.len_utf8(),
        };
        if let Some(comment) = rest.strip_prefix(COMMENT)
            && let Some(end) = comment.find(COMMENT)
        {
            count += 1;
            rest = comment.get(end + COMMENT.len()..).unwrap_or_default();
            starts_a_line = false;
            continue;
        }
        let taken = rest.get(..length).unwrap_or(rest);
        kept.push_str(taken);
        starts_a_line = taken.ends_with('\n');
        rest = rest.get(length..).unwrap_or_default();
    }
    (kept, count)
}

fn fence_of(line: &str) -> Option<&str> {
    let start = line.trim_start_matches([' ', '\t', '>']);
    let start = start.strip_prefix("- ").unwrap_or(start).trim_start();
    let sign = start.chars().next().filter(|sign| "`~".contains(*sign))?;
    let length = start.chars().take_while(|letter| *letter == sign).count();
    let marker = start.get(..length).filter(|_| length >= 3)?;
    let is_inline = sign == '`' && start.get(length..).is_some_and(|rest| rest.contains('`'));
    (!is_inline).then_some(marker)
}

fn closes(open: &str, marker: &str, line: &str) -> bool {
    marker.starts_with(open) && line.trim_end().ends_with(marker)
}

fn code_length(text: &str) -> usize {
    let sign_count = text.chars().take_while(|letter| *letter == '`').count();
    let signs = text.get(..sign_count).unwrap_or_default();
    let mut from = sign_count;
    while let Some(found) = text.get(from..).and_then(|rest| rest.find(signs)) {
        let start = from + found;
        let inside = text.get(sign_count..start).unwrap_or_default();
        if inside.contains("\n\n") {
            break;
        }
        let run = text.get(start..).unwrap_or_default();
        let length = run.chars().take_while(|letter| *letter == '`').count();
        if length == sign_count {
            return start + length;
        }
        from = start + length;
    }
    sign_count
}

pub fn callout_head(quote: &str) -> Option<CalloutHead> {
    let line = quote.split('\n').next().unwrap_or(quote);
    let rest = line.trim_start_matches([' ', '>']).strip_prefix("[!")?;
    let (name, title) = rest.split_once(']')?;
    let name = name.split('|').next().unwrap_or(name).trim();
    if name.is_empty() {
        return None;
    }
    let (kind, usual) = match name.to_lowercase().as_str() {
        "tip" | "hint" | "important" | "success" | "check" | "done" => ("tip", "Tip"),
        "warning" | "caution" | "attention" | "failure" | "fail" | "missing" | "danger"
        | "error" | "bug" => ("warning", "Warning"),
        _ => ("note", "Note"),
    };
    let title = title.strip_prefix(['-', '+']).unwrap_or(title).trim();
    let title = plain_text(title);
    let title = if title.is_empty() {
        capitalised(name)
    } else {
        title
    };
    Some(CalloutHead {
        kind,
        title: Some(title).filter(|title| title != usual),
        length: line.len(),
    })
}

fn capitalised(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn plain_text(markdown: &str) -> String {
    let events = Parser::new_ext(markdown, VAULT_SYNTAX | Options::ENABLE_STRIKETHROUGH);
    let mut plain = String::new();
    for event in events {
        match event {
            Event::Text(text)
            | Event::Code(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text) => plain.push_str(&text),
            _ => {}
        }
    }
    plain.replace("==", "")
}

pub fn shown_target(address: &str) -> String {
    let address = address.trim_start_matches('#');
    address.replace('#', " > ")
}

pub fn split_width(description: &str) -> (&str, Option<u32>) {
    let (before, last) = description.rsplit_once('|').unwrap_or(("", description));
    let width = last.split(['x', 'X']).next().unwrap_or(last).trim();
    let is_size = last
        .trim()
        .chars()
        .all(|letter| letter.is_ascii_digit() || matches!(letter, 'x' | 'X'));
    match width.parse().ok().filter(|_| is_size) {
        Some(width) => (before, Some(width)),
        None => (description, None),
    }
}

impl OpenVault<'_> {
    pub fn finished(&mut self, text: Text, node: Id, before: Option<Id>) -> Text {
        let (text, name) = without_place(text);
        if let Some(name) = name {
            let place = if text.is_empty() { before } else { Some(node) };
            self.places.extend(place.map(|place| (name, place)));
        }
        with_highlights(text)
    }
}

fn without_place(text: Text) -> (Text, Option<String>) {
    let content = text.as_str();
    let start = content.rfind('^');
    let name = start.and_then(|start| content.get(start + 1..));
    let before = start.and_then(|start| content.get(..start));
    let (Some(name), Some(before)) = (name, before) else {
        return (text, None);
    };
    let is_name = !name.is_empty()
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
    if !is_name || !(before.is_empty() || before.ends_with(char::is_whitespace)) {
        return (text, None);
    }
    let name = name.to_owned();
    let kept = before.trim_end().chars().count();
    let kept = CharOffset(u32::try_from(kept).unwrap_or(u32::MAX));
    let kept = text.slice(CharOffset(0), kept).unwrap_or_default();
    (kept, Some(name))
}

#[cfg(test)]
mod tests {
    use super::{callout_head, split_width, without_comments};

    #[test]
    fn comments_are_taken_out_but_not_from_code() {
        for (text, kept, count) in [
            ("a %%b%% c", "a  c", 1),
            ("a\n%%\nb\n\nc\n%%\nd", "a\n\nd", 1),
            ("50%% of it", "50%% of it", 0),
            ("`%%a%%` %%b%%", "`%%a%%` ", 1),
            ("```\n%%a%%\n```\n%%b%%", "```\n%%a%%\n```\n", 1),
            ("> ~~~\n> %%a%%\n> ~~~\n", "> ~~~\n> %%a%%\n> ~~~\n", 0),
            ("a ` b %%c%%", "a ` b ", 1),
            ("é%%ü%%é", "éé", 1),
            ("\\%%a%%b%%", "\\%%a", 1),
        ] {
            assert_eq!(without_comments(text), (kept.to_owned(), count), "{text}");
        }
    }

    #[test]
    fn callouts_keep_their_kind_as_a_title() {
        let read = |quote: &str| callout_head(quote).map(|head| (head.kind, head.title));
        let titled = |kind, title: &str| Some((kind, Some(title.to_owned())));
        assert_eq!(read("> [!info]"), titled("note", "Info"));
        assert_eq!(read("> [!note]\n> a"), Some(("note", None)));
        assert_eq!(
            read("> [!Tip]- How **it** `goes`"),
            titled("tip", "How it goes")
        );
        assert_eq!(read("> > [!bug|wide]+"), titled("warning", "Bug"));
        assert_eq!(read("> [a]"), None);
        assert_eq!(read("> [!]"), None);
    }

    #[test]
    fn the_width_of_a_picture_is_read_from_its_description() {
        assert_eq!(split_width("200"), ("", Some(200)));
        assert_eq!(split_width("a map|200x100"), ("a map", Some(200)));
        assert_eq!(split_width("a|b"), ("a|b", None));
        assert_eq!(split_width("1914 map"), ("1914 map", None));
        assert_eq!(split_width(""), ("", None));
    }
}
