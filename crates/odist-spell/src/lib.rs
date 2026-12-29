mod checker;
#[cfg(test)]
mod checker_tests;
mod count;
mod dictionaries;
mod own_words;
mod speller;
mod words;

pub use checker::{Checker, UnknownWords, Wanted};
pub use count::{UnknownCount, count_unknown};
pub use dictionaries::{DictionaryId, DictionaryProblem};
pub use own_words::OwnWords;
pub use speller::{MOST_SUGGESTIONS, Speller};
