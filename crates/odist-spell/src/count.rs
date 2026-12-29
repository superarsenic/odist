use crate::own_words::{plain, stem_of};
use crate::{Checker, Wanted};
use odist_core::Document;
use std::cmp::Reverse;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownCount {
    pub word: String,
    pub count: usize,
}

fn without_ending(word: &str) -> &str {
    let length = stem_of(&plain(word)).map(|(stem, _)| stem.chars().count());
    let end = length.and_then(|length| word.char_indices().nth(length));
    end.map_or(word, |(end, _)| word.get(..end).unwrap_or(word))
}

pub fn count_unknown<'a>(
    documents: impl Iterator<Item = &'a Document>,
    wanted: &Wanted,
) -> Vec<UnknownCount> {
    let mut found: HashMap<String, UnknownCount> = HashMap::new();
    for document in documents {
        let unknown = Checker::default().check(document, wanted);
        for block in document.blocks() {
            let ranges = unknown.in_node(block).into_iter();
            let words = block.text().into_iter().flat_map(|text| {
                ranges
                    .clone()
                    .filter_map(|range| text.slice(range.start, range.end))
            });
            for word in words {
                let word = without_ending(word.as_str());
                let known = found.entry(plain(word).into_owned());
                let known = known.or_insert_with(|| UnknownCount {
                    word: word.to_owned(),
                    count: 0,
                });
                known.count += 1;
            }
        }
    }
    let mut counts: Vec<UnknownCount> = found.into_values().collect();
    counts.sort_by_cached_key(|one| {
        (
            Reverse(one.count),
            one.word.to_lowercase(),
            one.word.clone(),
        )
    });
    counts
}
