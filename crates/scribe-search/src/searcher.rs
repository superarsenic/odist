use crate::touched::Touched;
use crate::{CharRange, Pattern, SearchError};
use scribe_core::{Document, Id, Node, Position, Selection, Text, Transaction};
use std::collections::{HashMap, HashSet};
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

type Ranges = Arc<[CharRange]>;

#[derive(Clone, Debug, Default)]
pub struct DocumentSearcher {
    pattern: Option<Pattern>,
    document: Option<Document>,
    ranges: Vec<Ranges>,
    first_match: Vec<usize>,
    paragraphs_searched: usize,
}

impl DocumentSearcher {
    pub fn set_pattern(&mut self, pattern: Option<Pattern>) {
        self.pattern = pattern;
        self.forget();
    }

    pub fn update(&mut self, document: &Document) -> Result<(), SearchError> {
        self.ranges = self.search(document).inspect_err(|_| self.forget())?;
        self.document = Some(document.clone());
        self.count_matches();
        Ok(())
    }

    pub fn follow(
        &mut self,
        document: &Document,
        transaction: &Transaction,
    ) -> Result<(), SearchError> {
        let touched = Touched::by(transaction);
        if touched.moves_blocks || self.document.is_none() {
            return self.update(document);
        }
        let started = Instant::now();
        let mut searched = HashMap::new();
        for id in &touched.nodes {
            let block = document.node(*id).zip(document.block_index(*id));
            if let Some((node, block)) = block {
                let ranges = self.find_in_time(node, started);
                searched.insert(block, ranges.inspect_err(|_| self.forget())?);
            }
        }
        let replaced: HashSet<usize> = touched
            .nodes
            .iter()
            .filter_map(|id| self.block_index(*id))
            .collect();
        self.exchange(&replaced, searched);
        self.document = Some(document.clone());
        self.count_matches();
        Ok(())
    }

    pub fn count(&self) -> usize {
        self.first_match.last().copied().unwrap_or(0)
    }

    pub fn paragraphs_searched(&self) -> usize {
        self.paragraphs_searched
    }

    pub fn matches_in(&self, node: Id) -> &[CharRange] {
        self.block_index(node)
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
            node: self.document.as_ref()?.block_at(block)?.id,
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
            .and_then(|found| Some((found, self.block_index(found.node)?)))
        else {
            return Ok(None);
        };
        let place = found.index - self.first_match[block];
        Ok(self
            .replacements_in(found.node, replacement)?
            .into_iter()
            .nth(place))
    }

    pub fn replacements(&self, replacement: &str) -> Result<Vec<TextReplacement>, SearchError> {
        let mut all = Vec::with_capacity(self.count());
        let blocks = self.document.iter().flat_map(Document::blocks);
        for (node, ranges) in blocks.zip(&self.ranges) {
            if !ranges.is_empty() {
                all.extend(self.replacements_in(node.id, replacement)?);
            }
        }
        Ok(all)
    }

    fn replacements_in(
        &self,
        node: Id,
        replacement: &str,
    ) -> Result<Vec<TextReplacement>, SearchError> {
        let (Some(pattern), Some(block)) = (&self.pattern, self.block(node)) else {
            return Ok(Vec::new());
        };
        let replacements = pattern.replace(text_of(block), replacement)?;
        Ok(replacements
            .into_iter()
            .map(|change| TextReplacement {
                node,
                range: change.range,
                text: change.text,
            })
            .collect())
    }

    fn search(&mut self, document: &Document) -> Result<Vec<Ranges>, SearchError> {
        let started = Instant::now();
        document
            .blocks()
            .map(|block| match self.known_ranges(block) {
                Some(known) => Ok(known),
                None => self.find_in_time(block, started),
            })
            .collect()
    }

    fn find_in_time(&mut self, block: &Node, started: Instant) -> Result<Ranges, SearchError> {
        if started.elapsed() > TIME_LIMIT {
            return Err(SearchError::TooComplex);
        }
        let Some(pattern) = &self.pattern else {
            return Ok(Ranges::default());
        };
        self.paragraphs_searched += 1;
        pattern.find(text_of(block)).map(Ranges::from)
    }

    fn exchange(&mut self, replaced: &HashSet<usize>, mut searched: HashMap<usize, Ranges>) {
        let others_stay = replaced.len() == searched.len()
            && replaced.iter().all(|block| searched.contains_key(block));
        if others_stay {
            for (block, ranges) in searched {
                self.ranges[block] = ranges;
            }
            return;
        }
        let blocks = self.ranges.len() + searched.len() - replaced.len();
        let mut kept = std::mem::take(&mut self.ranges)
            .into_iter()
            .enumerate()
            .filter(|(block, _)| !replaced.contains(block))
            .map(|(_, ranges)| ranges);
        self.ranges = (0..blocks)
            .filter_map(|block| searched.remove(&block).or_else(|| kept.next()))
            .collect();
    }

    fn known_ranges(&self, block: &Arc<Node>) -> Option<Ranges> {
        let searched = self.block(block.id)?;
        let same = Arc::ptr_eq(searched, block) || text_of(searched) == text_of(block);
        same.then(|| self.ranges.get(self.block_index(block.id)?).cloned())
            .flatten()
    }

    fn matches_before(&self, position: &Position) -> usize {
        let Some(block) = self.block_index(position.node) else {
            return 0;
        };
        let inside = self.ranges[block].partition_point(|range| range.start < position.offset);
        self.first_match[block] + inside
    }

    fn count_matches(&mut self) {
        let mut before = 0;
        self.first_match.clear();
        self.first_match.push(before);
        self.first_match.extend(self.ranges.iter().map(|found| {
            before += found.len();
            before
        }));
    }

    fn ordered(&self, selection: &Selection) -> (Position, Position) {
        self.document
            .as_ref()
            .map_or((selection.anchor, selection.caret), |document| {
                document.ordered(*selection)
            })
    }

    fn block(&self, id: Id) -> Option<&Arc<Node>> {
        self.document.as_ref()?.node(id)
    }

    fn block_index(&self, id: Id) -> Option<usize> {
        self.document.as_ref()?.block_index(id)
    }

    fn forget(&mut self) {
        self.document = None;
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
    use crate::sample::{
        at, document_from, document_of, paragraph, rewritten, started_with, with_text,
    };
    use crate::{Options, Pattern, SearchError};
    use proptest::prelude::*;
    use scribe_core::{Content, Document, Node, NodeKind, Selection};

    const REGEX: Options = Options {
        match_case: false,
        whole_word: false,
        regular_expression: true,
    };

    fn searcher_for(document: &Document, source: &str) -> DocumentSearcher {
        let mut searcher = DocumentSearcher::default();
        searcher.set_pattern(Some(Pattern::compile(source, REGEX).unwrap()));
        searcher.update(document).unwrap();
        searcher
    }

    fn texts_after(document: &Document, replacements: &[TextReplacement]) -> Vec<String> {
        document
            .blocks()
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
        let document = document_of(&["cat dog cat", "", "cat"]);
        let searcher = searcher_for(&document, "cat");
        assert_eq!(searcher.count(), 3);
        let mut selection = Selection::at(at(&document, 0, 2));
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
        let document = document_of(&["a cat"]);
        let searcher = searcher_for(&document, "cat");
        let backwards = Selection {
            anchor: at(&document, 0, 5),
            caret: at(&document, 0, 2),
        };
        assert_eq!(searcher.selected(&backwards), searcher.match_at(0));
    }

    #[test]
    fn nothing_is_found_without_matches_or_a_pattern() {
        let document = document_of(&["dog"]);
        let mut searcher = searcher_for(&document, "cat");
        let start = Selection::at(at(&document, 0, 0));
        assert_eq!(searcher.next(&start), None);
        assert_eq!(searcher.previous(&start), None);
        searcher.set_pattern(None);
        searcher.update(&document).unwrap();
        assert_eq!(searcher.count(), 0);
        assert_eq!(searcher.next(&start), None);
    }

    #[test]
    fn searching_goes_on_from_a_picture() {
        let picture = Node::new(NodeKind::Image, Content::Leaf);
        let document = document_from(vec![paragraph("cat"), picture, paragraph("cat")]);
        let searcher = searcher_for(&document, "cat");
        let on_picture = Selection::at(at(&document, 1, 0));
        assert_eq!(searcher.next(&on_picture).unwrap().index, 1);
        assert_eq!(searcher.previous(&on_picture).unwrap().index, 0);
    }

    #[test]
    fn replacing_uses_the_text_around_each_match() {
        let document = document_of(&["cat, cats", "cat"]);
        let searcher = searcher_for(&document, "cat(?=s)|(?<!, )cat");
        assert_eq!(searcher.count(), 3);
        let second = searcher.match_at(1).unwrap().selection();
        let one = searcher.replacement_of_selected(&second, "dog").unwrap();
        assert_eq!(texts_after(&document, one.as_slice()), ["cat, dogs", "cat"]);
        let all = searcher.replacements("[$0]").unwrap();
        assert_eq!(texts_after(&document, &all), ["[cat], [cat]s", "[cat]"]);
        assert_eq!(
            searcher.replacements("$3"),
            Err(SearchError::InvalidReplacement)
        );
        let elsewhere = Selection::at(at(&document, 0, 1));
        assert_eq!(
            searcher.replacement_of_selected(&elsewhere, "dog"),
            Ok(None)
        );
    }

    #[test]
    fn only_changed_paragraphs_are_searched_again() {
        let mut nodes = vec![paragraph("cat"), paragraph("dog"), paragraph("cat")];
        let mut searcher = searcher_for(&document_from(nodes.clone()), "cat");
        assert_eq!(searcher.paragraphs_searched(), 3);
        nodes[1] = with_text(&nodes[1], "cat cat");
        nodes.swap(0, 2);
        searcher.update(&document_from(nodes)).unwrap();
        assert_eq!(searcher.count(), 4);
        assert_eq!(searcher.paragraphs_searched(), 4);
    }

    #[test]
    fn typing_searches_only_the_paragraph_it_changes() {
        let document = document_of(&["cat", "dog", "cat"]);
        let mut searcher = searcher_for(&document, "cat");
        let (after, change) = rewritten(&document, 1, "cat cat");
        searcher.follow(&after, &change).unwrap();
        assert_eq!(searcher.count(), 4);
        assert_eq!(searcher.match_at(2).unwrap().node, at(&after, 1, 0).node);
        assert_eq!(searcher.match_at(3).unwrap().node, at(&after, 2, 0).node);
        assert_eq!(searcher.paragraphs_searched(), 4);
    }

    #[test]
    fn a_new_paragraph_is_found_when_following() {
        let document = document_of(&["cat"]);
        let mut searcher = searcher_for(&document, "cat");
        let (after, insertion) = started_with(&document, paragraph("cats"));
        searcher.follow(&after, &insertion).unwrap();
        assert_eq!(searcher.count(), 2);
        assert_eq!(searcher.match_at(0).unwrap().node, at(&after, 0, 0).node);
        assert_eq!(searcher.paragraphs_searched(), 2);
    }

    #[test]
    fn an_endless_search_forgets_its_matches() {
        let document = document_of(&["aab"]);
        let mut searcher = searcher_for(&document, r"(a+)+\1b");
        let longer = document_of(&[&"a".repeat(40)]);
        assert_eq!(searcher.update(&longer), Err(SearchError::TooComplex));
        assert_eq!(searcher.count(), 0);
        assert_eq!(searcher.next(&Selection::at(at(&document, 0, 0))), None);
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

    fn apply(nodes: &mut Vec<Node>, edit: &Edit) {
        let count = nodes.len();
        match edit {
            Edit::Rewrite(at, text) => nodes[at % count] = with_text(&nodes[at % count], text),
            Edit::Insert(at, text) => nodes.insert(at % (count + 1), paragraph(text)),
            Edit::Remove(at) if count > 1 => drop(nodes.remove(at % count)),
            Edit::Swap(from, to) => nodes.swap(from % count, to % count),
            Edit::Remove(_) => {}
        }
    }

    proptest! {
        #[test]
        fn updating_after_random_edits_finds_the_same_matches_as_searching_afresh(edits in edits()) {
            let mut nodes = vec![paragraph("abab"), paragraph("b"), paragraph("aab")];
            let mut incremental = searcher_for(&document_from(nodes.clone()), "a+b");
            for edit in &edits {
                apply(&mut nodes, edit);
                let document = document_from(nodes.clone());
                incremental.update(&document).unwrap();
                let fresh = searcher_for(&document, "a+b");
                prop_assert_eq!(incremental.count(), fresh.count());
                for index in 0..=fresh.count() {
                    prop_assert_eq!(incremental.match_at(index), fresh.match_at(index));
                }
            }
        }
    }
}
