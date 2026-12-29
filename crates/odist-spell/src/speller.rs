use crate::dictionaries::{DictionaryId, DictionaryProblem};
use crate::own_words::{OwnWords, stem_of};
use crate::words::{Compound, Words, is_checked, without_checks};
use spellbook::Dictionary;
use std::ops::Range;
use std::sync::OnceLock;

pub const MOST_SUGGESTIONS: usize = 6;
const LONGEST_WORD: usize = 60;

static LOADED: [OnceLock<Option<Speller>>; DictionaryId::ALL.len()] =
    [const { OnceLock::new() }; DictionaryId::ALL.len()];

pub struct Speller {
    id: DictionaryId,
    dictionary: Dictionary,
    additions: OwnWords,
    words: Words,
}

impl Speller {
    pub fn load(id: DictionaryId) -> Result<Self, DictionaryProblem> {
        Ok(Self {
            id,
            dictionary: id.load()?,
            additions: id.additions().collect(),
            words: Words::default(),
        })
    }

    pub fn for_language(tag: &str) -> Option<&'static Self> {
        let id = DictionaryId::for_language(tag)?;
        let place = DictionaryId::ALL.iter().position(|known| *known == id)?;
        LOADED[place].get_or_init(|| Self::load(id).ok()).as_ref()
    }

    pub const fn id(&self) -> DictionaryId {
        self.id
    }

    pub fn knows(&self, word: &str, own: &OwnWords) -> bool {
        let is_known = |word: &str| self.dictionary.check(word) || self.additions.has(word);
        let plain = crate::own_words::plain(word);
        if own.has(word) || is_known(&plain) {
            return true;
        }
        if self.id.is_english() {
            return stem_of(&plain).is_some_and(|(stem, _)| is_known(stem));
        }
        let joined = plain
            .rsplit_once('\'')
            .filter(|_| self.id.joins_with_apostrophe());
        joined.is_some_and(|(_, name)| own.has(name) || !is_checked(name, self.id.script()))
    }

    pub fn mistakes(&self, text: &str, own: &OwnWords) -> Vec<Range<usize>> {
        let left_out = without_checks(text);
        let mut found = Vec::new();
        for compound in self.words.in_text(text) {
            let is_left_out = compound.parts.first().is_some_and(|first| {
                left_out
                    .iter()
                    .any(|range| range.start <= first.start && first.end <= range.end)
            });
            if !is_left_out {
                self.look_at(text, &compound, own, &mut found);
            }
        }
        in_letters(text, found)
    }

    fn look_at(
        &self,
        text: &str,
        compound: &Compound,
        own: &OwnWords,
        found: &mut Vec<Range<usize>>,
    ) {
        if compound.parts.len() > 1 && self.knows(compound.whole, own) {
            return;
        }
        let last = compound.parts.len().saturating_sub(1);
        for (index, part) in compound.parts.iter().enumerate() {
            let word = text.get(part.clone()).unwrap_or_default();
            let has_dot = compound.has_dot_behind && index == last;
            if !self.is_fine(word, has_dot, own) {
                found.push(part.clone());
            }
        }
    }

    fn is_fine(&self, word: &str, has_dot_behind: bool, own: &OwnWords) -> bool {
        if !is_checked(word, self.id.script())
            || word.chars().count() > LONGEST_WORD
            || self.knows(word, own)
        {
            return true;
        }
        if has_dot_behind && self.dictionary.check(&format!("{word}.")) {
            return true;
        }
        word.contains('.')
            && word
                .split('.')
                .all(|part| !is_checked(part, self.id.script()) || self.knows(part, own))
    }

    pub fn suggestions(&self, word: &str, own: &OwnWords) -> Vec<String> {
        if word.chars().count() > LONGEST_WORD {
            return Vec::new();
        }
        let mut dictionary = Vec::new();
        self.dictionary.suggest(word, &mut dictionary);
        let is_curly = word.contains('’');
        let all = own.similar_to(word).into_iter();
        let all = all.chain(dictionary).chain(self.additions.similar_to(word));
        let mut chosen: Vec<String> = Vec::new();
        for suggestion in all {
            let suggestion = if is_curly {
                suggestion.replace('\'', "’")
            } else {
                suggestion
            };
            if suggestion != word && !chosen.contains(&suggestion) {
                chosen.push(suggestion);
            }
            if chosen.len() == MOST_SUGGESTIONS {
                break;
            }
        }
        chosen
    }
}

fn in_letters(text: &str, ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    let (mut bytes, mut letters) = (0, 0);
    let mut count_to = |end: usize| {
        letters += text.get(bytes..end).unwrap_or_default().chars().count();
        bytes = end;
        letters
    };
    let ranges = ranges.into_iter();
    ranges
        .map(|range| count_to(range.start)..count_to(range.end))
        .collect()
}
