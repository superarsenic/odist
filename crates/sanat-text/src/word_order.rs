use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::Locale;
use std::cmp::Ordering;

pub struct WordOrder(Option<CollatorBorrowed<'static>>);

impl WordOrder {
    pub fn of_language(tag: Option<&str>) -> Self {
        let locale = tag.and_then(|tag| Locale::try_from_str(tag).ok());
        let mut preferences = CollatorPreferences::from(&locale.unwrap_or(Locale::UNKNOWN));
        preferences.numeric_ordering = Some(CollationNumericOrdering::True);
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Secondary);
        Self(Collator::try_new(preferences, options).ok())
    }

    pub fn compare(&self, one: &str, other: &str) -> Ordering {
        match &self.0 {
            Some(collator) => collator.compare(one, other),
            None => one.to_lowercase().cmp(&other.to_lowercase()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted<'a>(language: Option<&str>, words: &[&'a str]) -> Vec<&'a str> {
        let order = WordOrder::of_language(language);
        let mut words = words.to_vec();
        words.sort_by(|one, other| order.compare(one, other));
        words
    }

    #[test]
    fn numbers_inside_words_count_and_capitals_do_not() {
        let words = ["Part 10", "part 2", "Part 1", "apple", "Banana"];
        let expected = ["apple", "Banana", "Part 1", "part 2", "Part 10"];
        assert_eq!(sorted(None, &words), expected);
        let order = WordOrder::of_language(Some("en-GB"));
        assert_eq!(order.compare("WORD", "word"), Ordering::Equal);
        assert_ne!(order.compare("resume", "résumé"), Ordering::Equal);
    }

    #[test]
    fn a_language_puts_its_letters_in_its_own_order() {
        let words = ["öljy", "zebra", "äiti", "omena", "auto"];
        let finnish = ["auto", "omena", "zebra", "äiti", "öljy"];
        let german = ["äiti", "auto", "öljy", "omena", "zebra"];
        assert_eq!(sorted(Some("fi-FI"), &words), finnish);
        assert_eq!(sorted(Some("de"), &words), german);
        assert_eq!(sorted(Some("no such language!"), &words), german);
    }
}
