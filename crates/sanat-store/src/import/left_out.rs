use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum LeftOut {
    #[error("the formatting of paragraph {0} cannot be read; its text is complete")]
    Formatting(usize),
    #[error("paragraph {0} holds characters that cannot be read")]
    Characters(usize),
    #[error("the {part} of paragraph or table part {number} cannot be read")]
    Attributes { number: usize, part: &'static str },
    #[error("{0} paragraphs or table parts have no place in the document")]
    WithoutPlace(usize),
    #[error("{0} comments or marked changes cannot be read")]
    Annotations(usize),
    #[error("the detail \u{201c}{0}\u{201d} of the chapter cannot be read")]
    Detail(String),
    #[error("the picture {0} is damaged")]
    Picture(String),
    #[error("the setting \u{201c}{0}\u{201d} cannot be read")]
    Setting(String),
    #[error("{0} styles of the project cannot be read")]
    Styles(usize),
    #[error("the part \u{201c}{0}\u{201d} of the file is damaged")]
    Table(&'static str),
    #[error("the file holds {0} more documents")]
    OtherDocuments(usize),
    #[error("the last changes, in the journal beside the file, cannot be read")]
    Journal,
    #[error("a part of the text lies in a damaged place of the file and is missing")]
    Paragraphs,
    #[error("{0} paragraphs lost their place and stand at the end of the text")]
    Moved(usize),
    #[error("the history of changes cannot be kept")]
    History,
    #[error("the text does not match its check value, so more of it may be wrong or outdated")]
    Unverified,
}
