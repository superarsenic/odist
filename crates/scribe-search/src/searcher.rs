use crate::{CharRange, Flow, Pattern, SearchError};
use scribe_core::{Document, Id, Node, Position, Selection, Text};
use std::cmp::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TIME_LIMIT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub index: usize,
    pub node: Id,
    pub range: CharRange,
}

impl Match {
    pub fn selection(&self) -> Selection {
        let at = |offset| Position {
            node: self.node,
            offset,
        };
        Selection {
            anchor: at(self.range.start),
            caret: at(self.range.end),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextReplacement {
    pub node: Id,
    pub range: CharRange,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct DocumentSearcher {
    pattern: Option<Pattern>,
    flow: Flow,
    ranges: Vec<Arc<[CharRange]>>,
    first_match: Vec<usize>,
    paragraphs_searched: usize,
}

impl DocumentSearcher {
    pub fn set_pattern(&mut self, pattern: Option<Pattern>) {
        self.pattern = pattern;
        self.forget();
    }

    pub fn update(&mut self, document: &Document) -> Result<(), SearchError> {
        self.update_flow(Flow::of(document))
    }

    pub fn update_flow(&mut self, flow: Flow) -> Result<(), SearchError> {
        let ranges = self.search(&flow).inspect_err(|_| self.forget())?;
        self.first_match = ranges
            .iter()
            .scan(0, |before, found| {
                *before += found.len();
                Some(*before)
            })
            .collect();
        self.first_match.insert(0, 0);
        self.ranges = ranges;
        self.flow = flow;
        Ok(())
    }

    pub fn count(&self) -> usize {
        self.first_match.last().copied().unwrap_or(0)
    }

    pub fn paragraphs_searched(&self) -> usize {
        self.paragraphs_searched
    }

    pub fn matches_in(&self, node: Id) -> &[CharRange] {
        self.flow
            .index_of(node)
            .and_then(|block| self.ranges.get(block))
            .map_or(&[], |ranges| ranges)
    }

    pub fn match_at(&self, index: usize) -> Option<Match> {
        let block = self
            .first_match
            .partition_point(|first| *first <= index)
            .checked_sub(1)?;
        let range = *self
            .ranges
            .get(block)?
            .get(index - self.first_match[block])?;
        Some(Match {
            index,
            node: self.flow.block(block)?.id,
            range,
        })
    }

    pub fn selected(&self, selection: &Selection) -> Option<Match> {
        let (start, end) = self.ordered(selection);
        self.match_at(self.matches_before(&start)).filter(|found| {
            found.selection()
                == Selection {
                    anchor: start,
                    caret: end,
                }
        })
    }

    pub fn next(&self, selection: &Selection) -> Option<Match> {
        let index = match self.selected(selection) {
            Some(current) => current.index + 1,
            None => self.matches_before(&self.ordered(selection).0),
        };
        self.match_at(index.checked_rem(self.count())?)
    }

    pub fn previous(&self, selection: &Selection) -> Option<Match> {
        let following = self.matches_before(&self.ordered(selection).0);
        let last = self.count().checked_sub(1)?;
        self.match_at(following.checked_sub(1).unwrap_or(last))
    }

    pub fn replacement_of_selected(
        &self,
        selection: &Selection,
        replacement: &str,
    ) -> Result<Option<TextReplacement>, SearchError> {
        let Some((found, block)) = self
            .selected(selection)
            .and_then(|found| Some((found, self.flow.index_of(found.node)?)))
        else {
            return Ok(None);
        };
        let place = found.index - self.first_match[block];
        Ok(self.replacements_in(block, replacement)?.nth(place))
    }

    pub fn replacements(&self, replacement: &str) -> Result<Vec<TextReplacement>, SearchError> {
        let mut all = Vec::with_capacity(self.count());
        for (block, ranges) in self.ranges.iter().enumerate() {
            if !ranges.is_empty() {
                all.extend(self.replacements_in(block, replacement)?);
            }
        }
        Ok(all)
    }

    fn replacements_in(
        &self,
        block: usize,
        replacement: &str,
    ) -> Result<impl Iterator<Item = TextReplacement> + use<>, SearchError> {
        let (Some(pattern), Some(node)) = (&self.pattern, self.flow.block(block)) else {
            return Ok(Vec::new().into_iter());
        };
        let node = node.id;
        let replacements: Vec<TextReplacement> = pattern
            .replace(self.flow.text(block), replacement)?
            .into_iter()
            .map(|change| TextReplacement {
                node,
                range: change.range,
                text: change.text,
            })
            .collect();
        Ok(replacements.into_iter())
    }

    fn search(&mut self, flow: &Flow) -> Result<Vec<Arc<[CharRange]>>, SearchError> {
        let started = Instant::now();
        let mut all = Vec::with_capacity(flow.len());
        for block in flow.blocks() {
            let known = self.known_ranges(block);
            all.push(match (known, &self.pattern) {
                (Some(known), _) => known,
                (None, Some(pattern)) => {
                    let found = pattern.find(text_of(block))?;
                    self.paragraphs_searched += 1;
                    if started.elapsed() > TIME_LIMIT {
                        return Err(SearchError::TooComplex);
                    }
                    found.into()
                }
                (None, None) => Arc::default(),
            });
        }
        Ok(all)
    }

    fn known_ranges(&self, block: &Arc<Node>) -> Option<Arc<[CharRange]>> {
        let index = self.flow.index_of(block.id)?;
        let searched = self.flow.block(index)?;
        let same = Arc::ptr_eq(searched, block) || text_of(searched) == text_of(block);
        same.then(|| self.ranges.get(index).cloned()).flatten()
    }

    fn matches_before(&self, position: &Position) -> usize {
        let Some(block) = self.flow.index_of(position.node) else {
            return 0;
        };
        let inside = self.ranges[block].partition_point(|range| range.start < position.offset);
        self.first_match[block] + inside
    }

    fn ordered(&self, selection: &Selection) -> (Position, Position) {
        match self.flow.compare(&selection.caret, &selection.anchor) {
            Ordering::Less => (selection.caret, selection.anchor),
            _ => (selection.anchor, selection.caret),
        }
    }

    fn forget(&mut self) {
        self.flow = Flow::default();
        self.ranges.clear();
        self.first_match.clear();
    }
}

fn text_of(block: &Node) -> &str {
    block.text().map_or("", Text::as_str)
}

#[cfg(test)]
mod tests {
    use super::{DocumentSearcher, TextReplacement};
    use crate::{Flow, Options, Pattern, SearchError};
    use proptest::prelude::*;
    use scribe_core::{Content, Node, NodeKind, Position, Selection, Text};
    use std::sync::Arc;

    const REGEX: Options = Options {
        match_case: false,
        whole_word: false,
        regular_expression: true,
    };

    fn paragraph(text: &str) -> Arc<Node> {
        Arc::new(Node::paragraph(Text::plain(text)))
    }

    fn flow_of(texts: &[&str]) -> Flow {
        Flow::from_blocks(texts.iter().map(|text| paragraph(text)).collect())
    }

    fn searcher_for(flow: &Flow, source: &str) -> DocumentSearcher {
        let mut searcher = DocumentSearcher::default();
        searcher.set_pattern(Some(Pattern::compile(source, REGEX).unwrap()));
        searcher.update_flow(flow.clone()).unwrap();
        searcher
    }

    fn at(flow: &Flow, block: usize, offset: u32) -> Position {
        Position::new(flow.blocks()[block].id, offset)
    }

    fn texts_after(flow: &Flow, replacements: &[TextReplacement]) -> Vec<String> {
        flow.blocks()
            .iter()
            .map(|block| {
                let mut text: Vec<char> = block.text().unwrap().as_str().chars().collect();
                for change in replacements.iter().rev().filter(|c| c.node == block.id) {
                    let range = change.range.start.0 as usize..change.range.end.0 as usize;
                    text.splice(range, change.text.chars());
                }
                text.into_iter().collect()
            })
            .collect()
    }

    #[test]
    fn next_and_previous_walk_the_matches_and_wrap_around() {
        let flow = flow_of(&["cat dog cat", "", "cat"]);
        let searcher = searcher_for(&flow, "cat");
        assert_eq!(searcher.count(), 3);
        let mut selection = Selection::at(at(&flow, 0, 2));
        assert_eq!(searcher.selected(&selection), None);
        let mut visited = Vec::new();
        for _ in 0..4 {
            let found = searcher.next(&selection).unwrap();
            visited.push(found.index);
            selection = found.selection();
            assert_eq!(searcher.selected(&selection), Some(found));
        }
        assert_eq!(visited, [1, 2, 0, 1]);
        assert_eq!(searcher.previous(&selection).unwrap().index, 0);
        let first = searcher.match_at(0).unwrap().selection();
        assert_eq!(searcher.previous(&first).unwrap().index, 2);
    }

    #[test]
    fn a_match_selected_backwards_is_still_the_selected_one() {
        let flow = flow_of(&["a cat"]);
        let searcher = searcher_for(&flow, "cat");
        let backwards = Selection {
            anchor: at(&flow, 0, 5),
            caret: at(&flow, 0, 2),
        };
        assert_eq!(searcher.selected(&backwards), searcher.match_at(0));
    }

    #[test]
    fn nothing_is_found_without_matches_or_a_pattern() {
        let flow = flow_of(&["dog"]);
        let mut searcher = searcher_for(&flow, "cat");
        let start = Selection::at(at(&flow, 0, 0));
        assert_eq!(searcher.next(&start), None);
        assert_eq!(searcher.previous(&start), None);
        searcher.set_pattern(None);
        searcher.update_flow(flow.clone()).unwrap();
        assert_eq!(searcher.count(), 0);
        assert_eq!(searcher.next(&start), None);
    }

    #[test]
    fn searching_goes_on_from_a_picture() {
        let picture = Arc::new(Node::new(NodeKind::Image, Content::Leaf));
        let flow = Flow::from_blocks(vec![paragraph("cat"), picture, paragraph("cat")]);
        let searcher = searcher_for(&flow, "cat");
        let on_picture = Selection::at(at(&flow, 1, 0));
        assert_eq!(searcher.next(&on_picture).unwrap().index, 1);
        assert_eq!(searcher.previous(&on_picture).unwrap().index, 0);
    }

    #[test]
    fn replacing_uses_the_text_around_each_match() {
        let flow = flow_of(&["cat, cats", "cat"]);
        let searcher = searcher_for(&flow, "cat(?=s)|(?<!, )cat");
        assert_eq!(searcher.count(), 3);
        let second = searcher.match_at(1).unwrap().selection();
        let one = searcher.replacement_of_selected(&second, "dog").unwrap();
        assert_eq!(texts_after(&flow, one.as_slice()), ["cat, dogs", "cat"]);
        let all = searcher.replacements("[$0]").unwrap();
        assert_eq!(texts_after(&flow, &all), ["[cat], [cat]s", "[cat]"]);
        assert_eq!(
            searcher.replacements("$3"),
            Err(SearchError::InvalidReplacement)
        );
        let elsewhere = Selection::at(at(&flow, 0, 1));
        assert_eq!(
            searcher.replacement_of_selected(&elsewhere, "dog"),
            Ok(None)
        );
    }

    #[test]
    fn only_changed_paragraphs_are_searched_again() {
        let flow = flow_of(&["cat", "dog", "cat"]);
        let mut searcher = searcher_for(&flow, "cat");
        assert_eq!(searcher.paragraphs_searched(), 3);
        let mut blocks = flow.blocks().to_vec();
        let changed = Node {
            content: Content::Text(Text::plain("cat cat")),
            ..Node::clone(&blocks[1])
        };
        blocks[1] = Arc::new(changed);
        blocks.swap(0, 2);
        searcher.update_flow(Flow::from_blocks(blocks)).unwrap();
        assert_eq!(searcher.count(), 4);
        assert_eq!(searcher.paragraphs_searched(), 4);
    }

    #[test]
    fn an_endless_search_forgets_its_matches() {
        let flow = flow_of(&["aab"]);
        let mut searcher = searcher_for(&flow, r"(a+)+\1b");
        let longer = flow_of(&[&"a".repeat(40)]);
        assert_eq!(searcher.update_flow(longer), Err(SearchError::TooComplex));
        assert_eq!(searcher.count(), 0);
        assert_eq!(searcher.next(&Selection::at(at(&flow, 0, 0))), None);
    }

    #[derive(Clone, Debug)]
    enum Edit {
        Rewrite(usize, String),
        Insert(usize, String),
        Remove(usize),
        Swap(usize, usize),
    }

    fn edits() -> impl Strategy<Value = Vec<Edit>> {
        let text = "[ab\u{2028}]{0,6}";
        let edit = prop_oneof![
            (any::<usize>(), text).prop_map(|(at, text)| Edit::Rewrite(at, text)),
            (any::<usize>(), text).prop_map(|(at, text)| Edit::Insert(at, text)),
            any::<usize>().prop_map(Edit::Remove),
            (any::<usize>(), any::<usize>()).prop_map(|(from, to)| Edit::Swap(from, to)),
        ];
        prop::collection::vec(edit, 1..40)
    }

    fn apply(blocks: &mut Vec<Arc<Node>>, edit: &Edit) {
        let count = blocks.len();
        match edit {
            Edit::Rewrite(at, text) if count > 0 => {
                let node = Node::clone(&blocks[at % count]);
                blocks[at % count] = Arc::new(Node {
                    content: Content::Text(Text::plain(text)),
                    ..node
                });
            }
            Edit::Insert(at, text) => blocks.insert(at % (count + 1), paragraph(text)),
            Edit::Remove(at) if count > 0 => drop(blocks.remove(at % count)),
            Edit::Swap(from, to) if count > 0 => blocks.swap(from % count, to % count),
            _ => {}
        }
    }

    proptest! {
        #[test]
        fn updating_after_random_edits_finds_the_same_matches_as_searching_afresh(edits in edits()) {
            let mut blocks = flow_of(&["abab", "b", "aab"]).blocks().to_vec();
            let mut incremental = searcher_for(&Flow::from_blocks(blocks.clone()), "a+b");
            for edit in &edits {
                apply(&mut blocks, edit);
                let flow = Flow::from_blocks(blocks.clone());
                incremental.update_flow(flow.clone()).unwrap();
                let fresh = searcher_for(&flow, "a+b");
                prop_assert_eq!(incremental.count(), fresh.count());
                for index in 0..=fresh.count() {
                    prop_assert_eq!(incremental.match_at(index), fresh.match_at(index));
                }
            }
        }
    }
}
