use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SearchError {
    #[error("Invalid expression")]
    InvalidPattern,
    #[error("Unknown group in replacement")]
    InvalidReplacement,
    #[error("Expression is too slow")]
    TooComplex,
}
