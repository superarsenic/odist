use crate::{CharRange, DocumentSearcher, Pattern, SearchError};
use odist_core::{
    Document, Id, Position, ResolvedStyles, Selection, Text, find_tagged, tag_keys_with_parents,
    written_tags,
};
use std::ops::Range;

const BEFORE: usize = 36;
const AFTER: usize = 160;
const CUT: char = '…';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excerpt {
    pub node: Id,
    pub range: CharRange,
    pub text: String,
    pub marked: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Excerpts {
    pub shown: Vec<Excerpt>,
    pub count: usize,
}

impl Excerpt {
    pub fn around(node: Id, range: CharRange, paragraph: &str, most_before: usize) -> Self {
        excerpt(node, range, paragraph, most_before)
    }

    pub fn selection(&self) -> Selection {
        Selection {
            anchor: Position::new(self.node, self.range.start.0),
            caret: Position::new(self.node, self.range.end.0),
        }
    }
}

impl Excerpts {
    pub fn of(document: &Document, pattern: Pattern, most: usize) -> Result<Self, SearchError> {
        let mut searcher = DocumentSearcher::default();
        searcher.set_pattern(Some(pattern));
        searcher.update(document)?;
        let count = searcher.count();
        let found = (0..count.min(most)).filter_map(|index| searcher.match_at(index));
        let shown = found.filter_map(|found| {
            let text = document.node(found.node)?.text()?;
            Some(excerpt(found.node, found.range, text.as_str(), BEFORE))
        });
        Ok(Self {
            shown: shown.collect(),
            count,
        })
    }

    pub fn tagged(
        document: &Document,
        styles: &ResolvedStyles,
        wanted: &[String],
        most: usize,
    ) -> Self {
        let places = find_tagged(document, styles, wanted);
        let shown = places.iter().take(most).map(|place| {
            let text = document.node(place.node).and_then(|node| node.text());
            let tags = text.map(written_tags).unwrap_or_default();
            let mut tags = tags.iter();
            let tag = tags.find(|tag| {
                let mut keys = tag_keys_with_parents(&tag.name);
                keys.any(|key| wanted.contains(&key))
            });
            let range = tag.map_or(CharRange::new(0, 0), |tag| {
                CharRange::new(tag.from.0, tag.to.0)
            });
            let text = text.map(Text::as_str).unwrap_or_default();
            excerpt(place.node, range, text, BEFORE)
        });
        Self {
            shown: shown.collect(),
            count: places.len(),
        }
    }
}

fn excerpt(node: Id, range: CharRange, paragraph: &str, most_before: usize) -> Excerpt {
    let (start, end) = (range.start.0 as usize, range.end.0 as usize);
    let first = start.saturating_sub(most_before);
    let mut around = paragraph.chars().skip(first).map(on_one_line);
    let before: String = around.by_ref().take(start - first).collect();
    let found: String = around.by_ref().take(end - start).take(AFTER).collect();
    let after: String = around.by_ref().take(AFTER).collect();
    let mut text = String::new();
    if first > 0 {
        text.push(CUT);
        let word = before.split_once(' ').map(|(_, rest)| rest);
        text.push_str(word.unwrap_or(&before).trim_start());
    } else {
        text.push_str(before.trim_start());
    }
    let marked = text.len()..text.len() + found.len();
    text.push_str(&found);
    text.push_str(after.trim_end());
    if around.next().is_some() {
        text.push(CUT);
    }
    Excerpt {
        node,
        range,
        text,
        marked,
    }
}

fn on_one_line(letter: char) -> char {
    let is_shown =
        !letter.is_whitespace() && !letter.is_control() && letter != odist_core::OBJECT_CHARACTER;
    if is_shown { letter } else { ' ' }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::sample::document_of;

    fn found(texts: &[&str], pattern: &str, most: usize) -> Excerpts {
        let pattern = Pattern::compile(pattern, Options::default()).unwrap();
        Excerpts::of(&document_of(texts), pattern, most).unwrap()
    }

    #[test]
    fn a_short_paragraph_is_shown_whole_with_its_match_marked() {
        let excerpts = found(&["Über den Fluss", "nothing", "a fluss"], "fluss", 10);
        assert_eq!(excerpts.count, 2);
        let first = &excerpts.shown[0];
        assert_eq!(first.text, "Über den Fluss");
        assert_eq!(&first.text[first.marked.clone()], "Fluss");
        assert_eq!(first.range, CharRange::new(9, 14));
        assert_eq!(
            &excerpts.shown[1].text[excerpts.shown[1].marked.clone()],
            "fluss"
        );
    }

    #[test]
    fn a_long_paragraph_is_cut_at_a_word_before_the_match() {
        let text = format!("{}needle{}", "words ".repeat(50), " after".repeat(80));
        let excerpts = found(&[&text], "needle", 10);
        let shown = &excerpts.shown[0];
        assert!(shown.text.starts_with("…words words"));
        assert!(shown.text.ends_with('…'));
        assert_eq!(&shown.text[shown.marked.clone()], "needle");
        assert!(shown.text.chars().count() <= BEFORE + AFTER + "needle".len() + 2);
    }

    #[test]
    fn line_breaks_and_pictures_become_spaces() {
        let excerpts = found(&["one\u{2028}two\u{fffc}three"], "two", 10);
        assert_eq!(excerpts.shown[0].text, "one two three");
    }

    #[test]
    fn all_matches_are_counted_but_only_some_are_shown() {
        let excerpts = found(&["a a a a", "a"], "a", 3);
        assert_eq!((excerpts.shown.len(), excerpts.count), (3, 5));
    }
}
