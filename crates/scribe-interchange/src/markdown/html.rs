use super::entities::with_entities;
use scribe_core::{CharacterStyleRef, Look, Marks};

const TAGS_WITHIN_TEXT: [&str; 5] = ["a", "span", "font", "small", "mark"];
const UNREADABLE_TAGS: [&str; 2] = ["script", "style"];
const COMMENT_START: &str = "<!--";
const COMMENT_END: &str = "-->";

#[derive(Debug, PartialEq, Eq)]
pub enum HtmlPart<'a> {
    Text(&'a str),
    Tag(Tag<'a>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Tag<'a> {
    pub name: String,
    pub is_closing: bool,
    attributes: &'a str,
}

pub struct HtmlParts<'a>(&'a str);

pub fn parts_of(html: &str) -> HtmlParts<'_> {
    HtmlParts(html)
}

impl<'a> Iterator for HtmlParts<'a> {
    type Item = HtmlPart<'a>;

    fn next(&mut self) -> Option<HtmlPart<'a>> {
        while !self.0.is_empty() {
            let start = self.0.find('<').unwrap_or(self.0.len());
            if start > 0 {
                return Some(HtmlPart::Text(self.take(start)));
            }
            if self.0.starts_with(COMMENT_START) {
                let end = self.0.find(COMMENT_END);
                self.take(end.map_or(self.0.len(), |end| end + COMMENT_END.len()));
                continue;
            }
            let names_a_tag = |next: char| next.is_ascii_alphabetic() || "/!?".contains(next);
            if !self.0.chars().nth(1).is_some_and(names_a_tag) {
                return Some(HtmlPart::Text(self.take(1)));
            }
            let tag = Tag::of(self.take(end_of_tag(self.0)));
            if !tag.is_closing && UNREADABLE_TAGS.contains(&tag.name.as_str()) {
                self.take(closing_tag_in(self.0, &tag.name));
                continue;
            }
            return Some(HtmlPart::Tag(tag));
        }
        None
    }
}

impl<'a> HtmlParts<'a> {
    fn take(&mut self, length: usize) -> &'a str {
        let (taken, rest) = self.0.split_at_checked(length).unwrap_or((self.0, ""));
        self.0 = rest;
        taken
    }
}

fn end_of_tag(html: &str) -> usize {
    let mut quote = None;
    for (index, letter) in html.char_indices().skip(1) {
        match (quote, letter) {
            (Some(open), letter) if letter == open => quote = None,
            (None, '"' | '\'') => quote = Some(letter),
            (None, '>') => return index + 1,
            _ => {}
        }
    }
    html.len()
}

fn closing_tag_in(html: &str, name: &str) -> usize {
    let mut candidates = html.match_indices("</").map(|(index, _)| index);
    let closes = |index: &usize| {
        let start = index + 2;
        html.get(start..start + name.len())
            .is_some_and(|found| found.eq_ignore_ascii_case(name))
    };
    candidates.find(closes).unwrap_or(html.len())
}

impl<'a> Tag<'a> {
    fn of(text: &'a str) -> Self {
        let text = text.strip_prefix('<').unwrap_or(text);
        let is_closing = text.starts_with('/');
        let text = text.strip_prefix('/').unwrap_or(text);
        let end = text.find(|letter: char| letter.is_ascii_whitespace() || "/>".contains(letter));
        let (name, attributes) = text.split_at(end.unwrap_or(text.len()));
        Self {
            name: name.to_ascii_lowercase(),
            is_closing,
            attributes,
        }
    }

    pub fn marks(&self) -> Option<Marks> {
        Some(Marks::of(match self.name.as_str() {
            "b" | "strong" => Look::BOLD,
            "i" | "em" => Look::ITALIC,
            "u" | "ins" => Look::UNDERLINE,
            "s" | "del" | "strike" => Look::STRIKETHROUGH,
            "sup" => Look::SUPERSCRIPT,
            "sub" => Look::SUBSCRIPT,
            "code" | "kbd" => return Some(code_marks()),
            _ => return None,
        }))
    }

    pub fn is_within_text(&self) -> bool {
        self.marks().is_some() || TAGS_WITHIN_TEXT.contains(&self.name.as_str())
    }

    pub fn attribute(&self, wanted: &str) -> String {
        let is_gap = |letter: char| letter.is_ascii_whitespace() || "/>".contains(letter);
        let mut rest = self.attributes;
        loop {
            rest = rest.trim_start_matches(is_gap);
            let Some(first) = rest.chars().next() else {
                return String::new();
            };
            let end = rest.find(|letter: char| letter == '=' || is_gap(letter));
            let end = end.unwrap_or(rest.len()).max(first.len_utf8());
            let (name, after) = rest.split_at(end);
            rest = after;
            let Some(value) = after.trim_start().strip_prefix('=') else {
                continue;
            };
            let (value, after) = value_in(value.trim_start());
            if name.eq_ignore_ascii_case(wanted) {
                return with_entities(value);
            }
            rest = after;
        }
    }
}

fn value_in(text: &str) -> (&str, &str) {
    for quote in ['"', '\''] {
        if let Some(quoted) = text.strip_prefix(quote) {
            return quoted.split_once(quote).unwrap_or((quoted, ""));
        }
    }
    let end = text.find(|letter: char| letter.is_ascii_whitespace() || letter == '>');
    text.split_at(end.unwrap_or(text.len()))
}

pub fn code_marks() -> Marks {
    Marks {
        style: Some(CharacterStyleRef::Code),
        ..Marks::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{HtmlPart, parts_of};

    fn shown(html: &str) -> Vec<String> {
        let parts = parts_of(html).map(|part| match part {
            HtmlPart::Text(text) => text.to_owned(),
            HtmlPart::Tag(tag) if tag.is_closing => format!("</{}>", tag.name),
            HtmlPart::Tag(tag) => format!("<{}>", tag.name),
        });
        parts.collect()
    }

    fn attribute(html: &str, name: &str) -> String {
        match parts_of(html).next() {
            Some(HtmlPart::Tag(tag)) => tag.attribute(name),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn html_is_cut_into_text_and_tags() {
        assert_eq!(
            shown("a<B title='x>y'>b</b >c"),
            ["a", "<b>", "b", "</b>", "c"]
        );
        assert_eq!(shown("1 < 2<!-- <b> -->!"), ["1 ", "<", " 2", "!"]);
        assert_eq!(shown("<script>a</b></SCRIPT>é"), ["</script>", "é"]);
        assert_eq!(shown("a<!-- open"), ["a"]);
        assert_eq!(shown("<é<b"), ["<", "é", "<b>"]);
    }

    #[test]
    fn attributes_are_read_with_and_without_quotes() {
        let tag = "<img alt='a \"b\"' src=\"x&amp;y.png\" = width=3 hidden/>";
        assert_eq!(attribute(tag, "alt"), "a \"b\"");
        assert_eq!(attribute(tag, "src"), "x&y.png");
        assert_eq!(attribute(tag, "width"), "3");
        assert_eq!(attribute(tag, "hidden"), "");
        assert_eq!(attribute("<img src='é", "src"), "é");
    }
}
