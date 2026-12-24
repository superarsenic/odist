use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PdfError {
    #[error("the document has no pages")]
    NoPages,
    #[error("a page cannot be {width} by {height} points large")]
    PageSize { width: String, height: String },
    #[error("a link leads to page {page}, but there are only {pages}")]
    NoSuchPage { page: usize, pages: usize },
    #[error("the font {name} cannot be put into a PDF: {reason}")]
    Font { name: String, reason: String },
    #[error("a damaged font or picture stopped the export")]
    Damaged,
    #[error("the PDF could not be made: {0}")]
    Other(String),
}
