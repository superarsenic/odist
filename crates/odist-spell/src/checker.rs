use crate::{OwnWords, Speller};
use odist_core::{
    AnnotationRole, AnnotationSet, CharOffset, CharacterStyleRef, Document, Id, Node, Text,
};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

const SOFT_HYPHEN: char = '\u{AD}';
const STALE_ENTRIES_ALLOWED: usize = 256;

#[derive(Clone, Debug)]
struct Checked {
    text: Text,
    unknown: Arc<[Range<u32>]>,
}

#[derive(Clone, Debug, Default)]
pub struct UnknownWords(Arc<HashMap<Id, Checked>>);

impl UnknownWords {
    pub fn count(&self) -> usize {
        self.0.values().map(|checked| checked.unknown.len()).sum()
    }

    pub fn in_node(&self, node: &Node) -> Vec<Range<CharOffset>> {
        let (Some(checked), Some(text)) = (self.0.get(&node.id), node.text()) else {
            return Vec::new();
        };
        let moved = Moved::between(checked.text.as_str(), text.as_str());
        let ranges = checked.unknown.iter();
        let ranges = ranges.filter_map(|range| moved.follow(range));
        ranges
            .map(|range| CharOffset(range.start)..CharOffset(range.end))
            .collect()
    }
}

struct Moved {
    is_same: bool,
    same_at_start: u32,
    same_from: u32,
    length_before: u32,
    length: u32,
}

impl Moved {
    fn between(before: &str, now: &str) -> Self {
        if before == now {
            return Self {
                is_same: true,
                same_at_start: 0,
                same_from: 0,
                length_before: 0,
                length: 0,
            };
        }
        let length_before = before.chars().count();
        let length = now.chars().count();
        let pairs = before.chars().zip(now.chars());
        let same_at_start = pairs.take_while(|(one, other)| one == other).count();
        let pairs = before.chars().rev().zip(now.chars().rev());
        let most = length.min(length_before) - same_at_start;
        let same_at_end = pairs
            .take(most)
            .take_while(|(one, other)| one == other)
            .count();
        Self {
            is_same: false,
            same_at_start: same_at_start as u32,
            same_from: (length_before - same_at_end) as u32,
            length_before: length_before as u32,
            length: length as u32,
        }
    }

    fn follow(&self, range: &Range<u32>) -> Option<Range<u32>> {
        if self.is_same || range.end < self.same_at_start {
            return Some(range.clone());
        }
        let moved = |at: u32| at + self.length - self.length_before;
        (range.start > self.same_from).then(|| moved(range.start)..moved(range.end))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub language: Arc<str>,
    pub own_words: Arc<OwnWords>,
}

impl Wanted {
    #[must_use]
    pub fn for_chapter(&self, document: &Document) -> Self {
        let own = document.language().map(Arc::from);
        Self {
            language: own.unwrap_or_else(|| Arc::clone(&self.language)),
            own_words: Arc::clone(&self.own_words),
        }
    }
}

#[derive(Default)]
pub struct Checker {
    cache: HashMap<Id, Checked>,
    wanted: Wanted,
}

impl Checker {
    pub fn check(&mut self, document: &Document, wanted: &Wanted) -> UnknownWords {
        let wanted = wanted.for_chapter(document);
        if self.wanted != wanted {
            self.wanted = wanted;
            self.cache.clear();
        }
        if self.cache.len() > document.block_count() + STALE_ENTRIES_ALLOWED {
            self.cache.retain(|id, _| document.node(*id).is_some());
        }
        let mut found = HashMap::new();
        for block in document.blocks() {
            if is_deleted(&block.annotations) {
                continue;
            }
            if let Some(checked) = block.text().and_then(|text| self.cached(block.id, text))
                && !checked.unknown.is_empty()
            {
                found.insert(block.id, checked);
            }
        }
        UnknownWords(Arc::new(found))
    }

    fn cached(&mut self, id: Id, text: &Text) -> Option<Checked> {
        if text.is_empty() {
            return None;
        }
        if let Some(known) = self.cache.get(&id).filter(|known| known.text == *text) {
            return Some(known.clone());
        }
        let checked = Checked {
            text: text.clone(),
            unknown: self.unknown_in(text).into(),
        };
        self.cache.insert(id, checked.clone());
        Some(checked)
    }

    fn unknown_in(&self, text: &Text) -> Vec<Range<u32>> {
        let usual = Arc::clone(&self.wanted.language);
        let mut languages: Vec<Arc<str>> = Vec::new();
        for run in text.runs() {
            let language = run.marks.language.as_ref().unwrap_or(&usual);
            if !languages.contains(language) {
                languages.push(Arc::clone(language));
            }
        }
        if languages.is_empty() {
            languages.push(Arc::clone(&usual));
        }
        let mut found = Vec::new();
        for language in languages {
            let Some(speller) = Speller::for_language(&language) else {
                continue;
            };
            let prose = Prose::of(text, &language, &usual);
            let mistakes = speller.mistakes(&prose.text, &self.wanted.own_words);
            found.extend(
                mistakes
                    .into_iter()
                    .filter_map(|range| prose.placed(&range)),
            );
        }
        found.sort_by_key(|range| range.start);
        found
    }
}

fn is_deleted(annotations: &AnnotationSet) -> bool {
    let mut marks = annotations.iter();
    marks.any(|mark| mark.role == AnnotationRole::Deletion)
}

struct Prose {
    text: String,
    places: Vec<u32>,
}

impl Prose {
    fn of(text: &Text, language: &str, usual: &str) -> Self {
        let mut prose = Self {
            text: String::with_capacity(text.as_str().len()),
            places: Vec::new(),
        };
        let runs = text.runs().iter();
        let mut marks_of =
            runs.flat_map(|run| std::iter::repeat_n(&run.marks, run.length as usize));
        for (letter, at) in text.as_str().chars().zip(0..) {
            let marks = marks_of.next();
            let is_gone = marks.is_some_and(|marks| is_deleted(&marks.annotations));
            if is_gone || letter == SOFT_HYPHEN {
                continue;
            }
            let own = marks.and_then(|marks| marks.language.as_deref());
            let is_code = marks.is_some_and(|marks| marks.style == Some(CharacterStyleRef::Code));
            let is_checked = own.unwrap_or(usual) == language && !is_code;
            prose.text.push(if is_checked { letter } else { ' ' });
            prose.places.push(at);
        }
        prose
    }

    fn placed(&self, range: &Range<usize>) -> Option<Range<u32>> {
        let start = *self.places.get(range.start)?;
        let last = *self.places.get(range.end.checked_sub(1)?)?;
        Some(start..last + 1)
    }
}
