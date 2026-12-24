mod counter;
mod error;
mod expression;
mod pattern;
#[cfg(test)]
mod sample;
mod searcher;
mod template;
mod touched;

pub use counter::{TextCounter, TextCounts};
pub use error::SearchError;
pub use pattern::{CharRange, Options, Pattern, Replacement};
pub use searcher::{DocumentSearcher, Match, TextReplacement};
