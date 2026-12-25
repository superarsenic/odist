use scribe_core::StructureError;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ImportError {
    #[error("the content is too large")]
    TooLarge,
    #[error("the content is too complex to read")]
    TooComplex,
    #[error("the work was cancelled")]
    Cancelled,
    #[error("the content holds no text")]
    NoContent,
    #[error("the file is not valid UTF-8")]
    NotText,
    #[error("the file is not valid JSON")]
    NotJson,
    #[error("the file is not a scribe JSON export")]
    NotScribe,
    #[error("the format version is missing")]
    MissingVersion,
    #[error("this build cannot read format version {0}")]
    UnknownVersion(u64),
    #[error("{0} is missing or damaged")]
    DamagedPart(&'static str),
    #[error("paragraph {number}: {problem}")]
    Block {
        number: usize,
        problem: &'static str,
    },
    #[error("table or box part {number}: {problem}")]
    Container {
        number: usize,
        problem: &'static str,
    },
    #[error("annotation {number}: {problem}")]
    Annotation {
        number: usize,
        problem: &'static str,
    },
    #[error("a picture in the file cannot be read")]
    Asset,
    #[error("the structure is damaged: {0}")]
    Structure(#[from] StructureError),
}
