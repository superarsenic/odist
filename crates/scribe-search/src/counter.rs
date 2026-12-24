use crate::Flow;
use icu_segmenter::options::WordBreakInvariantOptions;
use icu_segmenter::{WordSegmenter, WordSegmenterBorrowed};
use scribe_core::{CharOffset, Document, Id, LINE_BREAK, Node, OBJECT_CHARACTER, Selection, Text};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::{Add, AddAssign};
use std::sync::Arc;

const STALE_ENTRIES_ALLOWED: usize = 256;
const HYPHENS: [&str; 3] = ["-", "\u{2010}", "\u{2011}"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextCounts {
    pub words: usize,
    pub characters: usize,
    pub paragraphs: usize,
}

impl Add for TextCounts {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            words: self.words + other.words,
            characters: self.characters + other.characters,
            paragraphs: self.paragraphs + other.paragraphs,
        }
    }
}

impl AddAssign for TextCounts {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

struct Entry {
    block: Arc<Node>,
    counts: TextCounts,
}

pub struct TextCounter {
    segmenter: WordSegmenterBorrowed<'static>,
    cache: HashMap<Id, Entry>,
    paragraphs_counted: usize,
}

impl Default for TextCounter {
    fn default() -> Self {
        Self {
            segmenter: WordSegmenter::new_auto(WordBreakInvariantOptions::default()),
            cache: HashMap::new(),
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
        self.count_flow(&Flow::of(document))
    }

    pub fn count_flow(&mut self, flow: &Flow) -> TextCounts {
        if self.cache.len() > flow.len() + STALE_ENTRIES_ALLOWED {
            self.cache.retain(|id, _| flow.index_of(*id).is_some());
        }
        self.count_blocks(flow.blocks())
    }

    pub fn count_blocks(&mut self, blocks: &[Arc<Node>]) -> TextCounts {
        blocks.iter().fold(TextCounts::default(), |total, block| {
            total + self.cached(block)
        })
    }

    pub fn count_selection(&mut self, flow: &Flow, selection: &Selection) -> TextCounts {
        let (start, end) = match flow.compare(&selection.caret, &selection.anchor) {
            Ordering::Less => (selection.caret, selection.anchor),
            _ => (selection.anchor, selection.caret),
        };
        let (Some(first), Some(last)) = (flow.index_of(start.node), flow.index_of(end.node)) else {
            return TextCounts::default();
        };
        let mut total = TextCounts::default();
        for (index, block) in flow.blocks().iter().enumerate().take(last + 1).skip(first) {
            let length = block.text().map_or(CharOffset(0), Text::len);
            let from = if index == first {
                start.offset.min(length)
            } else {
                CharOffset(0)
            };
            let to = if index == last {
                end.offset.min(length)
            } else {
                length
            };
            total += if from == CharOffset(0) && to == length {
                self.cached(block)
            } else {
                self.count_part(block, from, to)
            };
        }
        total
    }

    pub fn paragraphs_counted(&self) -> usize {
        self.paragraphs_counted
    }

    fn count_part(&mut self, block: &Node, from: CharOffset, to: CharOffset) -> TextCounts {
        block
            .text()
            .and_then(|text| text.slice(from, to))
            .map_or_else(TextCounts::default, |part| self.count_text(part.as_str()))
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
    use crate::Flow;
    use scribe_core::{Content, Node, Position, Selection, Text};
    use std::sync::Arc;

    fn flow_of(texts: &[&str]) -> Flow {
        let paragraph = |text: &&str| Arc::new(Node::paragraph(Text::plain(text)));
        Flow::from_blocks(texts.iter().map(paragraph).collect())
    }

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
        let flow = flow_of(&["One two", "", "th\u{2028}ree"]);
        assert_eq!(counter.count_flow(&flow), counts(4, 12, 2));
    }

    #[test]
    fn only_edited_paragraphs_are_counted_again() {
        let mut counter = TextCounter::default();
        let before = flow_of(&["one", "two", "three"]);
        assert_eq!(counter.count_flow(&before).words, 3);
        assert_eq!(counter.paragraphs_counted(), 3);
        let mut blocks = before.blocks().to_vec();
        blocks[1] = Arc::new(Node {
            content: Content::Text(Text::plain("two more")),
            ..Node::clone(&blocks[1])
        });
        assert_eq!(counter.count_flow(&Flow::from_blocks(blocks)).words, 4);
        assert_eq!(counter.paragraphs_counted(), 4);
    }

    #[test]
    fn removed_paragraphs_are_forgotten_in_time() {
        let mut counter = TextCounter::default();
        counter.count_flow(&flow_of(&["word"; 1000]));
        counter.count_flow(&flow_of(&["word"]));
        assert_eq!(counter.cache.len(), 1);
    }

    #[test]
    fn a_selection_is_counted_in_either_direction() {
        let mut counter = TextCounter::default();
        let flow = flow_of(&["one two", "three", "four five"]);
        let start = Position::new(flow.blocks()[0].id, 4);
        let end = Position::new(flow.blocks()[2].id, 4);
        let selection = |anchor, caret| Selection { anchor, caret };
        let expected = counts(3, 12, 3);
        assert_eq!(
            counter.count_selection(&flow, &selection(start, end)),
            expected
        );
        assert_eq!(
            counter.count_selection(&flow, &selection(end, start)),
            expected
        );
        assert_eq!(
            counter.count_selection(&flow, &Selection::at(start)),
            TextCounts::default()
        );
    }

    #[test]
    fn images_in_the_text_are_neither_words_nor_characters() {
        let mut counter = TextCounter::default();
        assert_eq!(counter.count_text("one \u{FFFC} two"), counts(2, 8, 1));
    }
}
