use std::borrow::Cow;
use std::collections::BTreeSet;

const FARTHEST: usize = 2;
const SHORTEST_WITH_TWO: usize = 6;

pub(crate) fn plain(word: &str) -> Cow<'_, str> {
    if word.contains('’') {
        Cow::Owned(word.replace('’', "'"))
    } else {
        Cow::Borrowed(word)
    }
}

pub(crate) fn stem_of(word: &str) -> Option<(&str, &str)> {
    let length = word.len().checked_sub(2)?;
    let (stem, ending) = word.split_at_checked(length)?;
    (!stem.is_empty() && ending.eq_ignore_ascii_case("'s")).then_some((stem, ending))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnWords(BTreeSet<String>);

impl OwnWords {
    pub fn add(&mut self, word: &str) -> bool {
        let word = plain(word.trim());
        let word = stem_of(&word).map_or(&*word, |(stem, _)| stem);
        !word.is_empty() && self.0.insert(word.to_owned())
    }

    pub fn remove(&mut self, word: &str) -> bool {
        self.0.remove(&*plain(word.trim()))
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn has(&self, word: &str) -> bool {
        let word = plain(word);
        self.has_form(&word) || stem_of(&word).is_some_and(|(stem, _)| self.has_form(stem))
    }

    fn has_form(&self, word: &str) -> bool {
        if self.0.is_empty() {
            return false;
        }
        if self.0.contains(word) {
            return true;
        }
        let mut letters = word.chars();
        let starts_large = letters.next().is_some_and(char::is_uppercase);
        let goes_on_small = !letters.any(char::is_uppercase);
        starts_large && goes_on_small && self.0.contains(&word.to_lowercase())
    }

    pub(crate) fn similar_to(&self, word: &str) -> Vec<String> {
        let word = plain(word);
        let (stem, ending) = stem_of(&word).unwrap_or((&*word, ""));
        let wanted: Vec<char> = stem.to_lowercase().chars().collect();
        let farthest = if wanted.len() < SHORTEST_WITH_TWO {
            1
        } else {
            FARTHEST
        };
        let mut found: Vec<(usize, &str)> = self
            .iter()
            .filter_map(|own| {
                let letters: Vec<char> = own.to_lowercase().chars().collect();
                let distance = distance(&wanted, &letters, farthest)?;
                Some((distance, own))
            })
            .collect();
        found.sort_unstable();
        let found = found.into_iter().map(|(_, own)| format!("{own}{ending}"));
        found.collect()
    }
}

impl<'a> FromIterator<&'a str> for OwnWords {
    fn from_iter<I: IntoIterator<Item = &'a str>>(words: I) -> Self {
        let mut own = Self::default();
        for word in words {
            own.add(word);
        }
        own
    }
}

fn distance(a: &[char], b: &[char], farthest: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > farthest {
        return None;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            let changed = row[j] + usize::from(x != y);
            let mut least = changed.min(row[j + 1] + 1).min(next[j] + 1);
            let is_swapped = i > 0 && j > 0 && *x == b[j - 1] && a[i - 1] == *y;
            if is_swapped {
                least = least.min(before[j - 1] + 1);
            }
            next.push(least);
        }
        before = std::mem::replace(&mut row, next);
    }
    row.last().copied().filter(|distance| *distance <= farthest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_that_changed_places_are_one_step_apart() {
        let steps = |a: &str, b: &str| {
            let letters = |text: &str| text.chars().collect::<Vec<_>>();
            distance(&letters(a), &letters(b), 2)
        };
        assert_eq!(steps("strahd", "strahd"), Some(0));
        assert_eq!(steps("strhad", "strahd"), Some(1));
        assert_eq!(steps("strahdd", "strahd"), Some(1));
        assert_eq!(steps("strad", "strahd"), Some(1));
        assert_eq!(steps("", "ab"), Some(2));
        assert_eq!(steps("castle", "strahd"), None);
        assert_eq!(steps("a", "abcd"), None);
    }
}
