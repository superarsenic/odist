mod counter;
mod error;
mod excerpt;
mod expression;
mod matcher;
mod pattern;
#[cfg(test)]
mod sample;
mod searcher;
mod template;
mod touched;

pub use counter::{TextCounter, TextCounts};
pub use error::SearchError;
pub use excerpt::{Excerpt, Excerpts};
pub use pattern::{CharRange, Options, Pattern, Replacement};
pub use searcher::{DocumentSearcher, Match};
