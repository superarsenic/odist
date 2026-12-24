mod counter;
mod error;
mod expression;
mod flow;
mod pattern;
mod searcher;
mod template;

pub use counter::{TextCounter, TextCounts};
pub use error::SearchError;
pub use flow::Flow;
pub use pattern::{CharRange, Options, Pattern, Replacement};
pub use searcher::{DocumentSearcher, Match, TextReplacement};
