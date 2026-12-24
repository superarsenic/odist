use crate::touched::Touched;
use icu_segmenter::options::WordBreakInvariantOptions;
use icu_segmenter::{WordSegmenter, WordSegmenterBorrowed};
use scribe_core::{Document, Id, LINE_BREAK, Node, OBJECT_CHARACTER, Selection, Text, Transaction};
use std::collections::HashMap;
use std::iter::Sum;
use std::sync::Arc;

const STALE_ENTRIES_ALLOWED: usize = 256;
const HYPHENS: [&str; 3] = ["-", "\u{2010}", "\u{2011}"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextCounts {
    pub words: usize,
    pub characters: usize,
    pub paragraphs: usize,
}

impl Sum for TextCounts {
    fn sum<I: Iterator<Item = Self>>(counts: I) -> Self {
        counts.fold(Self::default(), |total, counts| Self {
            words: total.words + counts.words,
            characters: total.characters + counts.characters,
            paragraphs: total.paragraphs + counts.paragraphs,
        })
    }
}

impl TextCounts {
    fn exchanged(self, old: Self, new: Self) -> Self {
        Self {
            words: self.words + new.words - old.words,
            characters: self.characters + new.characters - old.characters,
            paragraphs: self.paragraphs + new.paragraphs - old.paragraphs,
        }
    }
}

struct Entry {
    block: Arc<Node>,
    counts: TextCounts,
}

pub struct TextCounter {
    segmenter: WordSegmenterBorrowed<'static>,
    cache: HashMap<Id, Entry>,
    counted: Option<Document>,
    total: TextCounts,
    paragraphs_counted: usize,
}

impl Default for TextCounter {
    fn default() -> Self {
        Self {
            segmenter: WordSegmenter::new_auto(WordBreakInvariantOptions::default()),
            cache: HashMap::new(),
            counted: None,
            total: TextCounts::default(),
            paragraphs_counted: 0,
        }
    }
}

impl TextCounter {
    pub fn count_text(&mut self, paragraph: &str) -> TextCounts {
        if paragraph.is_empty() {
            return TextCounts::default();
        }
        self.paragraphs_counted += 1;
        TextCounts {
            words: self.words(paragraph),
            characters: paragraph
                .chars()
                .filter(|c| ![LINE_BREAK, OBJECT_CHARACTER].contains(c))
                .count(),
            paragraphs: 1,
        }
    }

    pub fn count(&mut self, document: &Document) -> TextCounts {
        if self.cache.len() > document.block_count() + STALE_ENTRIES_ALLOWED {
            self.cache.retain(|id, _| document.node(*id).is_some());
        }
        self.total = self.count_blocks(document.blocks());
        self.counted = Some(document.clone());
        self.total
    }

    pub fn follow(&mut self, document: &Document, transaction: &Transaction) -> TextCounts {
        let Some(before) = self.counted.replace(document.clone()) else {
            return self.count(document);
        };
        for id in Touched::by(transaction).nodes {
            let old = self.counts_in(&before, id);
            let new = self.counts_in(document, id);
            self.total = self.total.exchanged(old, new);
            if document.node(id).is_none() {
                self.cache.remove(&id);
            }
        }
        self.total
    }

    fn counts_in(&mut self, document: &Document, id: Id) -> TextCounts {
        document
            .node(id)
            .map(|node| self.cached(node))
            .unwrap_or_default()
    }

    pub fn count_blocks<'d>(
        &mut self,
        blocks: impl IntoIterator<Item = &'d Arc<Node>>,
    ) -> TextCounts {
        blocks.into_iter().map(|block| self.cached(block)).sum()
    }

    pub fn count_selection(&mut self, document: &Document, selection: Selection) -> TextCounts {
        document
            .selected_spans(selection)
            .into_iter()
            .filter_map(|span| {
                let block = document.node(span.node)?;
                let is_whole = span.from.0 == 0 && span.to.0 == block.text_length();
                Some(if is_whole {
                    self.cached(block)
                } else {
                    self.count_text(block.text()?.slice(span.from, span.to)?.as_str())
                })
            })
            .sum()
    }

    pub fn paragraphs_counted(&self) -> usize {
        self.paragraphs_counted
    }

    fn cached(&mut self, block: &Arc<Node>) -> TextCounts {
        let text = block.text().map_or("", Text::as_str);
        let known = self.cache.get(&block.id).filter(|entry| {
            Arc::ptr_eq(&entry.block, block) || entry.block.text().map_or("", Text::as_str) == text
        });
        let counts = match known {
            Some(entry) => entry.counts,
            None => self.count_text(text),
        };
        let block = Arc::clone(block);
        self.cache.insert(block.id, Entry { block, counts });
        counts
    }

    fn words(&self, text: &str) -> usize {
        let mut count = 0;
        let mut start = 0;
        let mut joined = false;
        let mut after_word = false;
        for (end, kind) in self.segmenter.segment_str(text).iter_with_word_type() {
            let segment = text.get(start..end).unwrap_or_default();
            if kind.is_word_like() && !segment.is_empty() {
                count += usize::from(!joined);
                joined = false;
                after_word = true;
            } else {
                joined = after_word && HYPHENS.contains(&segment);
                after_word = false;
            }
            start = end;
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::{TextCounter, TextCounts};
    use crate::sample::{at, document_from, document_of, paragraph, rewritten, with_text};
    use scribe_core::Selection;

    fn counts(words: usize, characters: usize, paragraphs: usize) -> TextCounts {
        TextCounts {
            words,
            characters,
            paragraphs,
        }
    }

    #[test]
    fn words_are_counted_the_way_writers_expect() {
        let mut counter = TextCounter::default();
        let mut words = |text| counter.count_text(text).words;
        assert_eq!(words(""), 0);
        assert_eq!(words("  —  … !"), 0);
        assert_eq!(words("It was a dark night."), 5);
        assert_eq!(words("Don't stop, she said"), 4);
        assert_eq!(words("a well-known mother-in-law"), 3);
        assert_eq!(words("yes--no and yes - no"), 5);
        assert_eq!(words("roll 2d6 or 3.5"), 4);
        assert_eq!(words("one\u{2028}two"), 2);
        assert_eq!(words("Привет, мир"), 2);
        assert!(words("我喜欢写作") >= 2);
    }

    #[test]
    fn the_counts_of_a_document_leave_out_empty_paragraphs_and_line_breaks() {
        let mut counter = TextCounter::default();
        let document = document_of(&["One two", "", "th\u{2028}ree"]);
        assert_eq!(counter.count(&document), counts(4, 12, 2));
    }

    #[test]
    fn only_edited_paragraphs_are_counted_again() {
        let mut counter = TextCounter::default();
        let mut nodes = vec![paragraph("one"), paragraph("two"), paragraph("three")];
        assert_eq!(counter.count(&document_from(nodes.clone())).words, 3);
        assert_eq!(counter.paragraphs_counted(), 3);
        nodes[1] = with_text(&nodes[1], "two more");
        assert_eq!(counter.count(&document_from(nodes)).words, 4);
        assert_eq!(counter.paragraphs_counted(), 4);
    }

    #[test]
    fn following_an_edit_gives_the_same_counts_as_counting_afresh() {
        let mut counter = TextCounter::default();
        let mut document = document_of(&["one", "two words", "three"]);
        counter.count(&document);
        for text in ["two more words", "", "x"] {
            let (after, change) = rewritten(&document, 1, text);
            assert_eq!(
                counter.follow(&after, &change),
                TextCounter::default().count(&after)
            );
            document = after;
        }
        assert_eq!(counter.paragraphs_counted(), 5);
    }

    #[test]
    fn removed_paragraphs_are_forgotten_in_time() {
        let mut counter = TextCounter::default();
        counter.count(&document_of(&["word"; 1000]));
        counter.count(&document_of(&["word"]));
        assert_eq!(counter.cache.len(), 1);
    }

    #[test]
    fn a_selection_is_counted_in_either_direction() {
        let mut counter = TextCounter::default();
        let document = document_of(&["one two", "three", "four five"]);
        let start = at(&document, 0, 4);
        let end = at(&document, 2, 4);
        let selection = |anchor, caret| Selection { anchor, caret };
        let expected = counts(3, 12, 3);
        assert_eq!(
            counter.count_selection(&document, selection(start, end)),
            expected
        );
        assert_eq!(
            counter.count_selection(&document, selection(end, start)),
            expected
        );
        assert_eq!(
            counter.count_selection(&document, Selection::at(start)),
            TextCounts::default()
        );
    }

    #[test]
    fn images_in_the_text_are_neither_words_nor_characters() {
        let mut counter = TextCounter::default();
        assert_eq!(counter.count_text("one \u{FFFC} two"), counts(2, 8, 1));
    }
}
